export type Matchable = { readonly tag: string; readonly parent: Matchable | null; getAttribute: (name: string) => string | null };

type Test = (node: Matchable) => boolean;
type Step = { test: Test; near: boolean };

const ATTRIBUTE = /^\[([\w-]+)(?:(~?=)"([^"]*)"( i)?)?\]/;
const FUNCTION = /^:(is|where|not)\(/;
const TAG = /^(?:\*|[a-z][\w-]*)/i;
const VOID_TAGS = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"]);
const PIECE = /<!--[\s\S]*?-->|<\/([a-z][\w:-]*)\s*>|<([a-z][\w:-]*)((?:\s+[^\s=>/]+(?:=(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*\/?>|[^<]+|</gi;
const PAIR = /([^\s=>/]+)(?:=(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g;
const ENTITIES: Record<string, string> = { "&quot;": '"', "&#39;": "'", "&lt;": "<", "&gt;": ">", "&nbsp;": "\u00a0", "&amp;": "&" };

function decode(text: string): string {
  return text.replace(/&(?:quot|#39|lt|gt|nbsp|amp);/g, (entity) => ENTITIES[entity]);
}

function closing(text: string, open: number): number {
  let depth = 0;
  let quoted = false;
  for (let index = open; index < text.length; index += 1) {
    if (text[index] === '"') {
      quoted = !quoted;
    } else if (!quoted && text[index] === "(") {
      depth += 1;
    } else if (!quoted && text[index] === ")") {
      depth -= 1;
      if (depth === 0) {
        return index;
      }
    }
  }
  throw new Error(`unbalanced selector ${text}`);
}

function split(selector: string, separator: "," | " "): string[] {
  const parts: string[] = [];
  let depth = 0;
  let quoted = false;
  let part = "";
  for (const char of selector) {
    if (char === '"') {
      quoted = !quoted;
    } else if (!quoted && (char === "(" || char === "[")) {
      depth += 1;
    } else if (!quoted && (char === ")" || char === "]")) {
      depth -= 1;
    }
    if (char === separator && depth === 0 && !quoted) {
      parts.push(part);
      part = "";
    } else {
      part += char;
    }
  }
  return [...parts, part].map((entry) => entry.trim()).filter((entry) => entry !== "");
}

function attributeTest(name: string, operator: string | undefined, wanted: string, folded: boolean): Test {
  const fold = (value: string): string => (folded || name === "type" ? value.toLowerCase() : value);
  return (node) => {
    const value = node.getAttribute(name);
    if (value === null || operator === undefined) {
      return value !== null;
    }
    return operator === "=" ? fold(value) === fold(wanted) : fold(value).split(/\s+/).includes(fold(wanted));
  };
}

function compound(text: string): Test {
  const tests: Test[] = [];
  let rest = text;
  while (rest !== "") {
    const attribute = ATTRIBUTE.exec(rest);
    const called = FUNCTION.exec(rest);
    const tag = tests.length === 0 ? TAG.exec(rest) : null;
    if (attribute !== null) {
      tests.push(attributeTest(attribute[1], attribute[2], attribute[3] ?? "", attribute[4] !== undefined));
      rest = rest.slice(attribute[0].length);
    } else if (called !== null) {
      const end = closing(rest, called[0].length - 1);
      const inner = selectorTest(rest.slice(called[0].length, end));
      tests.push(called[1] === "not" ? (node) => !inner(node) : inner);
      rest = rest.slice(end + 1);
    } else if (tag !== null) {
      const name = tag[0].toLowerCase();
      tests.push((node) => name === "*" || node.tag.toLowerCase() === name);
      rest = rest.slice(tag[0].length);
    } else {
      throw new Error(`the test engine cannot read the selector ${text}`);
    }
  }
  return (node) => tests.every((test) => test(node));
}

function matchesSteps(node: Matchable, steps: readonly Step[]): boolean {
  const last = steps[steps.length - 1];
  if (!last.test(node)) {
    return false;
  }
  if (steps.length === 1) {
    return true;
  }
  const before = steps.slice(0, -1);
  for (let above = node.parent; above !== null; above = above.parent) {
    if (matchesSteps(above, before)) {
      return true;
    }
    if (last.near) {
      return false;
    }
  }
  return false;
}

function complexTest(selector: string): Test {
  const steps: Step[] = [];
  let near = false;
  for (const part of split(selector.replace(/\s*>\s*/g, " > "), " ")) {
    if (part === ">") {
      near = true;
    } else {
      steps.push({ test: compound(part), near });
      near = false;
    }
  }
  return (node) => matchesSteps(node, steps);
}

const compiled = new Map<string, Test>();

export function selectorTest(selector: string): Test {
  const known = compiled.get(selector);
  if (known !== undefined) {
    return known;
  }
  const choices = split(selector, ",").map(complexTest);
  const test: Test = (node) => choices.some((choice) => choice(node));
  compiled.set(selector, test);
  return test;
}

export class MarkupNode implements Matchable {
  readonly tag: string;
  readonly parent: MarkupNode | null;
  readonly attributes = new Map<string, string>();
  readonly children: MarkupNode[] = [];
  text = "";

  constructor(tag: string, parent: MarkupNode | null, attributes: Iterable<readonly [string, string]> = []) {
    this.tag = tag;
    this.parent = parent;
    for (const [name, value] of attributes) {
      this.attributes.set(name, value);
    }
    parent?.children.push(this);
  }

  getAttribute(name: string): string | null {
    return this.attributes.get(name) ?? null;
  }

  matches(selector: string): boolean {
    return selectorTest(selector)(this);
  }

  all(selector: string): MarkupNode[] {
    return this.children.flatMap((child) => [...(child.matches(selector) ? [child] : []), ...child.all(selector)]);
  }

  one(testid: string): MarkupNode {
    const found = this.all(`[data-testid="${testid}"]`);
    if (found.length !== 1) {
      throw new Error(`${found.length} elements named ${testid}`);
    }
    return found[0];
  }

  words(): string {
    return [this.text, ...this.children.map((child) => child.words())].join(" ").replace(/\s+/g, " ").trim();
  }
}

export function parseMarkup(html: string): MarkupNode {
  const root = new MarkupNode("body", null);
  let current = root;
  for (const [piece, closed, opened, attributes] of html.matchAll(PIECE)) {
    if (opened !== undefined) {
      const pairs = [...attributes.matchAll(PAIR)].map(([, name, double, single, bare]) => [name, decode(double ?? single ?? bare ?? "")] as const);
      const node = new MarkupNode(opened, current, pairs);
      if (!VOID_TAGS.has(opened.toLowerCase()) && !piece.endsWith("/>")) {
        current = node;
      }
    } else if (closed !== undefined) {
      if (current.tag !== closed || current.parent === null) {
        throw new Error(`unexpected </${closed}> in <${current.tag}>`);
      }
      current = current.parent;
    } else if (!piece.startsWith("<!--")) {
      current.text += decode(piece);
    }
  }
  if (current !== root) {
    throw new Error(`<${current.tag}> is never closed`);
  }
  return root;
}

export function lineageOf(node: MarkupNode, dropped: readonly string[] = []): MarkupNode {
  const chain = [node];
  while (chain[0].parent !== null) {
    chain.unshift(chain[0].parent);
  }
  const root = new MarkupNode("body", null);
  let last = root;
  for (const { tag, attributes } of chain.slice(1)) {
    last = new MarkupNode(tag, last, [...attributes].filter(([name]) => !dropped.includes(name)));
  }
  return root;
}

export type MarkupDocument = {
  querySelector: (selector: string) => MarkupNode | null;
  querySelectorAll: (selector: string) => MarkupNode[];
  getElementsByTagName: (tag: string) => MarkupNode[];
};

export function documentOf(root: MarkupNode): MarkupDocument {
  return {
    querySelector: (selector) => root.all(selector)[0] ?? null,
    querySelectorAll: (selector) => root.all(selector),
    getElementsByTagName: (tag) => root.all(tag),
  };
}

export function onDocument<T>(root: MarkupNode, run: () => T): T {
  const before = Object.getOwnPropertyDescriptor(globalThis, "document");
  Object.defineProperty(globalThis, "document", { configurable: true, writable: true, value: documentOf(root) });
  try {
    return run();
  } finally {
    if (before === undefined) {
      Reflect.deleteProperty(globalThis, "document");
    } else {
      Object.defineProperty(globalThis, "document", before);
    }
  }
}
