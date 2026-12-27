export class FakeStorage {
  readonly values = new Map<string, string>();
  refuse: boolean | ((key: string) => boolean) = false;

  getItem(key: string): string | null {
    return this.values.get(key) ?? null;
  }

  setItem(key: string, value: string): void {
    if (typeof this.refuse === "function" ? this.refuse(key) : this.refuse) {
      throw new DOMException("quota exceeded", "QuotaExceededError");
    }
    this.values.set(key, String(value));
  }

  removeItem(key: string): void {
    this.values.delete(key);
  }

  key(index: number): string | null {
    return [...this.values.keys()][index] ?? null;
  }

  get length(): number {
    return this.values.size;
  }
}

class FakeStyle {
  readonly values = new Map<string, string>();

  setProperty(name: string, value: string): void {
    this.values.set(name, value);
  }

  removeProperty(name: string): void {
    this.values.delete(name);
  }

  getPropertyValue(name: string): string {
    return this.values.get(name) ?? "";
  }
}

export class FakeElement extends EventTarget {
  readonly tag: string;
  readonly style = new FakeStyle();
  readonly dataset: Record<string, string> = {};
  readonly attributes = new Map<string, string>();
  children: FakeElement[] = [];
  parent: FakeElement | null = null;
  shadow: FakeElement | null = null;
  textContent = "";
  className = "";
  id = "";
  hidden = false;
  focused = 0;
  tabIndex = -1;
  type = "";
  src = "";
  adoptedStyleSheets: unknown[] = [];
  contentWindow: { posted: string[]; postMessage: (data: string) => void } | null = null;

  constructor(tag: string) {
    super();
    this.tag = tag;
    if (tag === "iframe") {
      const posted: string[] = [];
      this.contentWindow = { posted, postMessage: (data) => void posted.push(data) };
    }
  }

  setAttribute(name: string, value: string): void {
    this.attributes.set(name, value);
  }

  getAttribute(name: string): string | null {
    return this.attributes.get(name) ?? null;
  }

  hasAttribute(name: string): boolean {
    return this.attributes.has(name);
  }

  removeAttribute(name: string): void {
    this.attributes.delete(name);
  }

  append(...nodes: (FakeElement | string)[]): void {
    for (const entry of nodes) {
      const node = typeof entry === "string" ? Object.assign(new FakeElement("#text"), { textContent: entry }) : entry;
      node.parent = this;
      this.children.push(node);
    }
  }

  remove(): void {
    if (this.parent !== null) {
      this.parent.children = this.parent.children.filter((node) => node !== this);
      this.parent = null;
    }
  }

  attachShadow(): FakeElement {
    this.shadow = new FakeElement("#shadow");
    return this.shadow;
  }

  focus(): void {
    this.focused += 1;
  }

  click(): void {
    this.dispatchEvent(new Event("click"));
  }

  find(testid: string): FakeElement | null {
    if (this.attributes.get("data-testid") === testid || this.dataset.testid === testid) {
      return this;
    }
    for (const node of [...this.children, ...(this.shadow === null ? [] : [this.shadow])]) {
      const found = node.find(testid);
      if (found !== null) {
        return found;
      }
    }
    return null;
  }

  byId(id: string): FakeElement | null {
    if (this.id === id) {
      return this;
    }
    for (const node of this.children) {
      const found = node.byId(id);
      if (found !== null) {
        return found;
      }
    }
    return null;
  }

  querySelector(): null {
    return null;
  }

  querySelectorAll(): [] {
    return [];
  }
}

class FakeSheet {
  css = "";
  cssRules: unknown[] = [];

  replaceSync(css: string): void {
    this.css = css;
  }
}

class FakeObserver {
  observe(): void {
    return;
  }

  disconnect(): void {
    return;
  }
}

export type FakePage = {
  window: EventTarget & { location: URL & { reload: () => void }; reloads: number; name: string };
  document: EventTarget & { documentElement: FakeElement; body: FakeElement; adoptedStyleSheets: FakeSheet[]; visibilityState: string; wasDiscarded?: boolean };
  local: FakeStorage;
  session: FakeStorage;
};

function define(name: string, value: unknown): void {
  Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
}

export function installPage(origin = "https://rcord.test/"): FakePage {
  const local = new FakeStorage();
  const session = new FakeStorage();
  const location = Object.assign(new URL(origin), { reload: () => undefined }) as URL & { reload: () => void };
  const window = Object.assign(new EventTarget(), { location, reloads: 0, name: "" }) as FakePage["window"];
  location.reload = () => {
    window.reloads += 1;
  };
  const documentElement = new FakeElement("html");
  const body = new FakeElement("body");
  documentElement.append(body);
  const document = Object.assign(new EventTarget(), {
    documentElement,
    body,
    adoptedStyleSheets: [] as FakeSheet[],
    visibilityState: "visible",
    createElement: (tag: string) => new FakeElement(tag),
    createElementNS: (_: string, tag: string) => new FakeElement(tag),
    getElementById: (id: string) => documentElement.byId(id),
    querySelector: () => null,
    querySelectorAll: () => [],
    getElementsByTagName: () => [],
  }) as unknown as FakePage["document"];
  define("window", window);
  define("document", document);
  define("localStorage", local);
  define("sessionStorage", session);
  define("CSSStyleSheet", FakeSheet);
  define("MutationObserver", FakeObserver);
  define("requestAnimationFrame", (run: () => void) => setTimeout(run, 0));
  define("getComputedStyle", () => new FakeStyle());
  return { window, document, local, session };
}

export function storageEvent(key: string | null): Event {
  return Object.assign(new Event("storage"), { key });
}
