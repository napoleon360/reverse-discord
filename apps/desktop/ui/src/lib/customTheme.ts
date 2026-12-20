export const CSS_BUDGET_BYTES = 256 * 1024;
export const WALLPAPER_MAX_BYTES = 5 * 1024 * 1024;
export const WALLPAPER_TYPES: readonly string[] = ["image/png", "image/jpeg", "image/webp"];
export const THEMES_MAX = 32;
export const THEME_NAME_MAX = 64;
export const FONT_NAME_MAX = 64;
export const RADIUS_MIN = 0;
export const RADIUS_MAX = 20;
export const RESERVED_Z_INDEX = 2_000_000_000;
export const CSS_NESTING_MAX = 64;
export const PROTECTED_ATTRIBUTE = "data-rcord-protected";

export type CssIssueKind =
  | "import"
  | "network-url"
  | "unsafe-url"
  | "script-scheme"
  | "expression"
  | "behavior"
  | "binding"
  | "font-face"
  | "sensitive-selector"
  | "protected"
  | "at-rule"
  | "syntax"
  | "budget";

export type CssIssue = { kind: CssIssueKind; message: string; line: number; excerpt: string };

export type SanitizedCss = { css: string; issues: CssIssue[]; bytes: number; rules: number };

type TokenKind =
  | "ws"
  | "comment"
  | "ident"
  | "function"
  | "at"
  | "hash"
  | "string"
  | "bad-string"
  | "url"
  | "bad-url"
  | "number"
  | "percentage"
  | "dimension"
  | "delim"
  | "colon"
  | "semicolon"
  | "comma"
  | "open-square"
  | "close-square"
  | "open-paren"
  | "close-paren"
  | "open-curly"
  | "close-curly"
  | "cdo"
  | "cdc";

type Token = { kind: TokenKind; value: string; unit: string; line: number };

type Declaration = { kind: "declaration"; name: string; value: Token[]; important: boolean; line: number };

type StyleRule = { kind: "style"; prelude: Token[]; items: Item[]; line: number };

type AtRule = { kind: "at"; name: string; prelude: Token[]; items: Item[] | null; line: number };

type Item = Declaration | StyleRule | AtRule;

const MESSAGES: Readonly<Record<CssIssueKind, string>> = {
  import: "@import est interdit : un thème ne peut charger aucun fichier externe.",
  "network-url": "url() vers le réseau bloquée (http:, https:, //, ftp:, ws:, wss:).",
  "unsafe-url": "url() n'admet que des images intégrées (data:image/…) et des fragments (#id).",
  "script-scheme": "Schéma javascript: ou vbscript: bloqué.",
  expression: "expression() est interdit.",
  behavior: "La propriété behavior est interdite.",
  binding: "La propriété -moz-binding est interdite.",
  "font-face": "@font-face externe bloqué : seules les polices installées (local()) sont admises.",
  "sensitive-selector": "Sélecteur visant un attribut sensible (mot de passe, jeton, code) bloqué.",
  protected: "Règle visant une zone protégée (connexion, sudo, conversation secrète, mode sans échec) ou la plage de z-index réservée bloquée.",
  "at-rule": "Règle @ non autorisée dans un thème.",
  syntax: "Syntaxe invalide : bloc ignoré.",
  budget: "Le CSS personnalisé dépasse le plafond de 256 Ko.",
};

const ALLOWED_AT_RULES = new Set([
  "media",
  "supports",
  "keyframes",
  "-webkit-keyframes",
  "font-face",
  "layer",
  "container",
  "scope",
  "property",
  "counter-style",
  "starting-style",
]);

const BLOCK_AT_RULES = new Set(["media", "supports", "layer", "container", "scope", "starting-style"]);

const URL_FUNCTIONS = new Set(["url", "src"]);
const IMAGE_FUNCTIONS = new Set(["image-set", "-webkit-image-set", "image", "src"]);
const NETWORK_SCHEMES = ["http:", "https:", "ftp:", "ws:", "wss:"];
const SCRIPT_SCHEMES = ["javascript:", "vbscript:"];
const SENSITIVE_ATTRIBUTES = new Set(["value", "autocomplete", "data-token", "data-secret", "data-code"]);
const SENSITIVE_WORDS = /pass(word|wd)?|token|secret|totp|otp|mfa|csrf|backup|recovery|credential|api-?key|private/i;
const SENSITIVE_KEYWORDS: readonly string[] = [
  "password",
  "passwd",
  "token",
  "secret",
  "totp",
  "otp",
  "mfa",
  "csrf",
  "backup",
  "recovery",
  "credential",
  "apikey",
  "api-key",
  "private",
  "one-time-code",
];
const SAFE_INPUT_TYPES = new Set([
  "text",
  "search",
  "checkbox",
  "radio",
  "range",
  "number",
  "url",
  "color",
  "file",
  "button",
  "submit",
  "reset",
  "date",
  "time",
  "email",
  "tel",
  "image",
]);

const encoder = new TextEncoder();

export function cssBytes(text: string): number {
  return encoder.encode(text).length;
}

function isDigit(char: string | undefined): boolean {
  return char !== undefined && char >= "0" && char <= "9";
}

function isHex(char: string | undefined): boolean {
  return char !== undefined && /^[0-9a-fA-F]$/.test(char);
}

function isNameStart(char: string | undefined): boolean {
  if (char === undefined) {
    return false;
  }
  return /^[a-zA-Z_]$/.test(char) || char.charCodeAt(0) >= 0x80;
}

function isName(char: string | undefined): boolean {
  return isNameStart(char) || isDigit(char) || char === "-";
}

function isNewline(char: string | undefined): boolean {
  return char === "\n" || char === "\r" || char === "\f";
}

function isSpace(char: string | undefined): boolean {
  return char === " " || char === "\t" || isNewline(char);
}

function validEscape(first: string | undefined, second: string | undefined): boolean {
  return first === "\\" && second !== undefined && !isNewline(second);
}

function startsIdent(a: string | undefined, b: string | undefined, c: string | undefined): boolean {
  if (a === "-") {
    return isNameStart(b) || b === "-" || validEscape(b, c);
  }
  if (isNameStart(a)) {
    return true;
  }
  return validEscape(a, b);
}

function startsNumber(a: string | undefined, b: string | undefined, c: string | undefined): boolean {
  if (a === "+" || a === "-") {
    return isDigit(b) || (b === "." && isDigit(c));
  }
  if (a === ".") {
    return isDigit(b);
  }
  return isDigit(a);
}

class Tokenizer {
  private readonly chars: string[];
  private index = 0;
  private line = 1;

  constructor(source: string) {
    this.chars = [...source.replace(/\r\n?|\f/g, "\n").replace(/\0/g, "�")];
  }

  private peek(offset = 0): string | undefined {
    return this.chars[this.index + offset];
  }

  private take(): string | undefined {
    const char = this.chars[this.index];
    this.index += 1;
    if (char === "\n") {
      this.line += 1;
    }
    return char;
  }

  private escape(): string {
    const first = this.take();
    if (first === undefined) {
      return "�";
    }
    if (isHex(first)) {
      let hex = first;
      while (hex.length < 6 && isHex(this.peek())) {
        hex += this.take();
      }
      if (isSpace(this.peek())) {
        this.take();
      }
      const point = Number.parseInt(hex, 16);
      if (point === 0 || (point >= 0xd800 && point <= 0xdfff) || point > 0x10ffff) {
        return "�";
      }
      return String.fromCodePoint(point);
    }
    return first;
  }

  private name(): string {
    let result = "";
    for (;;) {
      const char = this.peek();
      if (isName(char)) {
        result += this.take();
      } else if (validEscape(char, this.peek(1))) {
        this.take();
        result += this.escape();
      } else {
        return result;
      }
    }
  }

  private numeric(line: number): Token {
    let repr = "";
    if (this.peek() === "+" || this.peek() === "-") {
      repr += this.take();
    }
    while (isDigit(this.peek())) {
      repr += this.take();
    }
    if (this.peek() === "." && isDigit(this.peek(1))) {
      repr += this.take();
      while (isDigit(this.peek())) {
        repr += this.take();
      }
    }
    const e = this.peek();
    if ((e === "e" || e === "E") && (isDigit(this.peek(1)) || ((this.peek(1) === "+" || this.peek(1) === "-") && isDigit(this.peek(2))))) {
      repr += this.take();
      if (this.peek() === "+" || this.peek() === "-") {
        repr += this.take();
      }
      while (isDigit(this.peek())) {
        repr += this.take();
      }
    }
    if (startsIdent(this.peek(), this.peek(1), this.peek(2))) {
      return { kind: "dimension", value: repr, unit: this.name(), line };
    }
    if (this.peek() === "%") {
      this.take();
      return { kind: "percentage", value: repr, unit: "", line };
    }
    return { kind: "number", value: repr, unit: "", line };
  }

  private string(quote: string, line: number): Token {
    let value = "";
    for (;;) {
      const char = this.take();
      if (char === undefined || char === quote) {
        return { kind: "string", value, unit: "", line };
      }
      if (isNewline(char)) {
        this.index -= 1;
        this.line -= 1;
        return { kind: "bad-string", value, unit: "", line };
      }
      if (char === "\\") {
        const next = this.peek();
        if (next === undefined) {
          continue;
        }
        if (isNewline(next)) {
          this.take();
          continue;
        }
        value += this.escape();
        continue;
      }
      value += char;
    }
  }

  private badUrl(line: number, value: string): Token {
    for (;;) {
      const char = this.take();
      if (char === undefined || char === ")") {
        return { kind: "bad-url", value, unit: "", line };
      }
      if (validEscape(char, this.peek())) {
        this.escape();
      }
    }
  }

  private url(line: number): Token {
    while (isSpace(this.peek())) {
      this.take();
    }
    let value = "";
    for (;;) {
      const char = this.take();
      if (char === undefined || char === ")") {
        return { kind: "url", value, unit: "", line };
      }
      if (isSpace(char)) {
        while (isSpace(this.peek())) {
          this.take();
        }
        if (this.peek() === ")" || this.peek() === undefined) {
          this.take();
          return { kind: "url", value, unit: "", line };
        }
        return this.badUrl(line, value);
      }
      if (char === '"' || char === "'" || char === "(" || /[\u0000-\u0008\u000b\u000e-\u001f\u007f]/.test(char)) {
        return this.badUrl(line, value);
      }
      if (char === "\\") {
        if (validEscape(char, this.peek())) {
          value += this.escape();
          continue;
        }
        return this.badUrl(line, value);
      }
      value += char;
    }
  }

  private identLike(line: number): Token {
    const name = this.name();
    if (name.toLowerCase() === "url" && this.peek() === "(") {
      this.take();
      let offset = 0;
      while (isSpace(this.peek(offset)) && isSpace(this.peek(offset + 1))) {
        offset += 1;
      }
      const next = isSpace(this.peek(offset)) ? this.peek(offset + 1) : this.peek(offset);
      if (next === '"' || next === "'") {
        return { kind: "function", value: name, unit: "", line };
      }
      return this.url(line);
    }
    if (this.peek() === "(") {
      this.take();
      return { kind: "function", value: name, unit: "", line };
    }
    return { kind: "ident", value: name, unit: "", line };
  }

  next(): Token | null {
    const line = this.line;
    const char = this.peek();
    if (char === undefined) {
      return null;
    }
    if (char === "/" && this.peek(1) === "*") {
      this.take();
      this.take();
      while (this.peek() !== undefined && !(this.peek() === "*" && this.peek(1) === "/")) {
        this.take();
      }
      this.take();
      this.take();
      return { kind: "comment", value: "", unit: "", line };
    }
    if (isSpace(char)) {
      while (isSpace(this.peek())) {
        this.take();
      }
      return { kind: "ws", value: " ", unit: "", line };
    }
    if (char === '"' || char === "'") {
      this.take();
      return this.string(char, line);
    }
    if (char === "#") {
      if (isName(this.peek(1)) || validEscape(this.peek(1), this.peek(2))) {
        this.take();
        return { kind: "hash", value: this.name(), unit: "", line };
      }
      this.take();
      return { kind: "delim", value: "#", unit: "", line };
    }
    if (startsNumber(char, this.peek(1), this.peek(2))) {
      return this.numeric(line);
    }
    if (char === "<" && this.peek(1) === "!" && this.peek(2) === "-" && this.peek(3) === "-") {
      this.index += 4;
      return { kind: "cdo", value: "", unit: "", line };
    }
    if (char === "-" && this.peek(1) === "-" && this.peek(2) === ">") {
      this.index += 3;
      return { kind: "cdc", value: "", unit: "", line };
    }
    if (startsIdent(char, this.peek(1), this.peek(2))) {
      return this.identLike(line);
    }
    if (char === "@") {
      this.take();
      if (startsIdent(this.peek(), this.peek(1), this.peek(2))) {
        return { kind: "at", value: this.name(), unit: "", line };
      }
      return { kind: "delim", value: "@", unit: "", line };
    }
    this.take();
    const simple: Record<string, TokenKind> = {
      ":": "colon",
      ";": "semicolon",
      ",": "comma",
      "[": "open-square",
      "]": "close-square",
      "(": "open-paren",
      ")": "close-paren",
      "{": "open-curly",
      "}": "close-curly",
    };
    const kind = simple[char];
    return { kind: kind ?? "delim", value: char, unit: "", line };
  }
}

function tokenize(source: string): Token[] {
  const tokenizer = new Tokenizer(source);
  const tokens: Token[] = [];
  for (;;) {
    const token = tokenizer.next();
    if (token === null) {
      return tokens;
    }
    tokens.push(token);
  }
}

class Parser {
  private index = 0;
  private readonly tokens: Token[];

  constructor(tokens: Token[]) {
    this.tokens = tokens;
  }

  private peek(): Token | undefined {
    return this.tokens[this.index];
  }

  private skipSpace(): void {
    while (this.peek()?.kind === "ws" || this.peek()?.kind === "comment") {
      this.index += 1;
    }
  }

  private component(into: Token[]): void {
    const token = this.tokens[this.index];
    this.index += 1;
    into.push(token);
    const closer =
      token.kind === "open-paren" || token.kind === "function"
        ? "close-paren"
        : token.kind === "open-square"
          ? "close-square"
          : token.kind === "open-curly"
            ? "close-curly"
            : null;
    if (closer === null) {
      return;
    }
    while (this.index < this.tokens.length) {
      const next = this.tokens[this.index];
      if (next.kind === closer) {
        this.index += 1;
        into.push(next);
        return;
      }
      this.component(into);
    }
  }

  private block(): Item[] {
    const items: Item[] = [];
    for (;;) {
      this.skipSpace();
      const token = this.peek();
      if (token === undefined) {
        return items;
      }
      if (token.kind === "close-curly") {
        this.index += 1;
        return items;
      }
      if (token.kind === "semicolon") {
        this.index += 1;
        continue;
      }
      if (token.kind === "at") {
        items.push(this.atRule());
        continue;
      }
      const start = this.index;
      const collected: Token[] = [];
      let nested = false;
      while (this.index < this.tokens.length) {
        const next = this.tokens[this.index];
        if (next.kind === "semicolon" || next.kind === "close-curly") {
          break;
        }
        if (next.kind === "open-curly") {
          nested = true;
          break;
        }
        this.component(collected);
      }
      if (nested) {
        this.index += 1;
        items.push({ kind: "style", prelude: collected, items: this.block(), line: this.tokens[start].line });
        continue;
      }
      if (this.peek()?.kind === "semicolon") {
        this.index += 1;
      }
      const declaration = toDeclaration(collected);
      if (declaration !== null) {
        items.push(declaration);
      }
    }
  }

  private atRule(): AtRule {
    const head = this.tokens[this.index];
    this.index += 1;
    const prelude: Token[] = [];
    while (this.index < this.tokens.length) {
      const next = this.tokens[this.index];
      if (next.kind === "semicolon") {
        this.index += 1;
        return { kind: "at", name: head.value.toLowerCase(), prelude, items: null, line: head.line };
      }
      if (next.kind === "close-curly") {
        return { kind: "at", name: head.value.toLowerCase(), prelude, items: null, line: head.line };
      }
      if (next.kind === "open-curly") {
        this.index += 1;
        return { kind: "at", name: head.value.toLowerCase(), prelude, items: this.block(), line: head.line };
      }
      this.component(prelude);
    }
    return { kind: "at", name: head.value.toLowerCase(), prelude, items: null, line: head.line };
  }

  stylesheet(): Item[] {
    const items: Item[] = [];
    for (;;) {
      this.skipSpace();
      const token = this.peek();
      if (token === undefined) {
        return items;
      }
      if (token.kind === "cdo" || token.kind === "cdc" || token.kind === "semicolon" || token.kind === "close-curly") {
        this.index += 1;
        continue;
      }
      if (token.kind === "at") {
        items.push(this.atRule());
        continue;
      }
      const prelude: Token[] = [];
      let opened = false;
      while (this.index < this.tokens.length) {
        const next = this.tokens[this.index];
        if (next.kind === "open-curly") {
          opened = true;
          this.index += 1;
          break;
        }
        this.component(prelude);
      }
      if (opened) {
        items.push({ kind: "style", prelude, items: this.block(), line: token.line });
      }
    }
  }
}

function trimSpace(tokens: Token[]): Token[] {
  let start = 0;
  let end = tokens.length;
  while (start < end && (tokens[start].kind === "ws" || tokens[start].kind === "comment")) {
    start += 1;
  }
  while (end > start && (tokens[end - 1].kind === "ws" || tokens[end - 1].kind === "comment")) {
    end -= 1;
  }
  return tokens.slice(start, end);
}

function toDeclaration(tokens: Token[]): Declaration | null {
  const trimmed = trimSpace(tokens);
  const head = trimmed[0];
  if (head === undefined || head.kind !== "ident") {
    return null;
  }
  let index = 1;
  while (trimmed[index]?.kind === "ws" || trimmed[index]?.kind === "comment") {
    index += 1;
  }
  if (trimmed[index]?.kind !== "colon") {
    return null;
  }
  let value = trimSpace(trimmed.slice(index + 1));
  let important = false;
  const last = value[value.length - 1];
  if (last?.kind === "ident" && last.value.toLowerCase() === "important") {
    const before = trimSpace(value.slice(0, -1));
    const bang = before[before.length - 1];
    if (bang?.kind === "delim" && bang.value === "!") {
      important = true;
      value = trimSpace(before.slice(0, -1));
    }
  }
  return { kind: "declaration", name: head.value, value, important, line: head.line };
}

function cleanUrl(value: string): string {
  return value
    .replace(/[\t\n\r]/g, "")
    .replace(/^[\u0000- ]+|[\u0000- ]+$/g, "")
    .toLowerCase();
}

export function urlVerdict(value: string, context: "image" | "font"): CssIssueKind | null {
  const cleaned = cleanUrl(value);
  if (SCRIPT_SCHEMES.some((scheme) => cleaned.startsWith(scheme))) {
    return "script-scheme";
  }
  if (cleaned.startsWith("//") || cleaned.startsWith("\\\\") || NETWORK_SCHEMES.some((scheme) => cleaned.startsWith(scheme))) {
    return "network-url";
  }
  if (context === "image" && (cleaned.startsWith("#") || /^data:image\/(png|jpeg|gif|webp|avif|svg\+xml)[;,]/.test(cleaned))) {
    return null;
  }
  if (context === "font" && /^data:(font\/[a-z0-9.+-]+|application\/(x-)?font-[a-z0-9.+-]+)[;,]/.test(cleaned)) {
    return null;
  }
  return "unsafe-url";
}

function sensitiveWord(value: string): boolean {
  return SENSITIVE_WORDS.test(value);
}

function attributeSensitive(name: string, operator: string, value: string | null, negated: boolean): boolean {
  if (SENSITIVE_ATTRIBUTES.has(name) || sensitiveWord(name)) {
    return true;
  }
  if (value === null) {
    return false;
  }
  if (sensitiveWord(value)) {
    return true;
  }
  if (operator !== "=" && SENSITIVE_KEYWORDS.some((keyword) => keyword.includes(value))) {
    return true;
  }
  return name === "type" && (operator !== "=" || !SAFE_INPUT_TYPES.has(value) || negated);
}

function attributeIssue(inside: Token[], negated: boolean): boolean {
  const parts = inside.filter((part) => part.kind !== "ws" && part.kind !== "comment");
  if (parts.some((part) => part.kind !== "ident" && part.kind !== "string" && part.kind !== "delim")) {
    return true;
  }
  const nameIndex = parts.findIndex((part) => part.kind === "ident");
  if (nameIndex < 0) {
    return true;
  }
  const name = parts[nameIndex].value.toLowerCase();
  let cursor = nameIndex + 1;
  let operator = "";
  while (parts[cursor]?.kind === "delim") {
    operator += parts[cursor].value;
    cursor += 1;
  }
  const target = parts[cursor];
  const value = operator === "" || target === undefined ? null : target.value.toLowerCase();
  return attributeSensitive(name, operator, value, negated);
}

const MATH_FUNCTIONS = new Set([
  "calc",
  "min",
  "max",
  "clamp",
  "round",
  "mod",
  "rem",
  "abs",
  "sign",
  "pow",
  "sqrt",
  "hypot",
  "log",
  "exp",
  "sin",
  "cos",
  "tan",
  "asin",
  "acos",
  "atan",
  "atan2",
  "-webkit-calc",
  "-moz-calc",
]);

function protectedName(value: string): boolean {
  const lowered = value.toLowerCase();
  return lowered.includes("rcord-protected") || lowered.includes("rcord-safe-guard");
}

function protectedSelector(prelude: Token[]): boolean {
  return prelude.some((token) => (token.kind === "ident" || token.kind === "hash" || token.kind === "string") && protectedName(token.value));
}

function protectedDeclaration(name: string, tokens: Token[]): boolean {
  return protectedName(name) || tokens.some((token) => (token.kind === "ident" || token.kind === "function") && protectedName(token.value));
}

function numberOf(token: Token): number | null {
  if (token.kind !== "number" && token.kind !== "dimension" && token.kind !== "percentage") {
    return null;
  }
  const value = Number(token.value);
  return Number.isFinite(value) ? Math.abs(value) : Number.POSITIVE_INFINITY;
}

function reservedValue(name: string, tokens: Token[]): boolean {
  const lowered = name.toLowerCase();
  const custom = lowered.startsWith("--");
  if (!custom && lowered !== "z-index") {
    return false;
  }
  if (tokens.some((token) => (numberOf(token) ?? 0) >= RESERVED_Z_INDEX)) {
    return true;
  }
  const functions = tokens.filter((token) => token.kind === "function").map((token) => token.value.toLowerCase());
  if (!custom) {
    return functions.some((fn) => fn !== "var");
  }
  if (!functions.some((fn) => MATH_FUNCTIONS.has(fn))) {
    return false;
  }
  if (functions.some((fn) => fn === "pow" || fn === "exp" || fn === "hypot")) {
    return true;
  }
  let product = 1;
  for (const token of tokens) {
    const value = numberOf(token);
    if (value !== null && value > 1) {
      product *= value;
    }
  }
  return product >= RESERVED_Z_INDEX;
}

function selectorIssue(prelude: Token[]): boolean {
  const stack: string[] = [];
  for (let index = 0; index < prelude.length; index += 1) {
    const token = prelude[index];
    if (token.kind === "function") {
      stack.push(token.value.toLowerCase());
      continue;
    }
    if (token.kind === "open-paren") {
      stack.push("(");
      continue;
    }
    if (token.kind === "close-paren") {
      stack.pop();
      continue;
    }
    if (token.kind === "hash" && sensitiveWord(token.value)) {
      return true;
    }
    if (token.kind === "delim" && token.value === "." && prelude[index + 1]?.kind === "ident" && sensitiveWord(prelude[index + 1].value)) {
      return true;
    }
    if (token.kind !== "open-square") {
      continue;
    }
    const inside: Token[] = [];
    let depth = 1;
    let cursor = index + 1;
    while (cursor < prelude.length && depth > 0) {
      const next = prelude[cursor];
      if (next.kind === "open-square") {
        depth += 1;
      } else if (next.kind === "close-square") {
        depth -= 1;
        if (depth === 0) {
          break;
        }
      }
      inside.push(next);
      cursor += 1;
    }
    if (attributeIssue(inside, stack.includes("not"))) {
      return true;
    }
    index = cursor;
  }
  return false;
}

function valueIssue(tokens: Token[], context: "image" | "font", custom: boolean): CssIssueKind | null {
  const stack: string[] = [];
  for (const token of tokens) {
    if (token.kind === "bad-url" || token.kind === "bad-string") {
      return "syntax";
    }
    if (token.kind === "url") {
      const verdict = urlVerdict(token.value, context);
      if (verdict !== null) {
        return verdict;
      }
      continue;
    }
    if (token.kind === "function") {
      const name = token.value.toLowerCase();
      if (name === "expression" || name.endsWith("-expression")) {
        return "expression";
      }
      if (name === "attr") {
        stack.push(name);
        continue;
      }
      if (name === "var" && stack.some((outer) => IMAGE_FUNCTIONS.has(outer) || URL_FUNCTIONS.has(outer))) {
        return "unsafe-url";
      }
      stack.push(name);
      continue;
    }
    if (token.kind === "open-paren") {
      stack.push("(");
      continue;
    }
    if (token.kind === "close-paren") {
      stack.pop();
      continue;
    }
    if (token.kind === "ident") {
      const lowered = token.value.toLowerCase();
      if (lowered === "expression") {
        return "expression";
      }
      if (stack[stack.length - 1] === "attr" && (SENSITIVE_ATTRIBUTES.has(lowered) || sensitiveWord(lowered))) {
        return "sensitive-selector";
      }
      continue;
    }
    if (token.kind === "string") {
      const cleaned = cleanUrl(token.value);
      if (SCRIPT_SCHEMES.some((scheme) => cleaned.includes(scheme))) {
        return "script-scheme";
      }
      const top = stack[stack.length - 1];
      if (top !== undefined && (URL_FUNCTIONS.has(top) || IMAGE_FUNCTIONS.has(top))) {
        const verdict = urlVerdict(token.value, context);
        if (verdict !== null) {
          return verdict;
        }
      } else if (custom && urlVerdict(token.value, context) === "network-url") {
        return "network-url";
      }
    }
  }
  return null;
}

function escapeCodePoint(char: string): string {
  return `\\${char.codePointAt(0)?.toString(16) ?? "fffd"} `;
}

function serializeName(value: string): string {
  let out = "";
  for (const char of value) {
    if (isName(char)) {
      out += char;
    } else if (/[\u0000-\u001f\u007f]/.test(char)) {
      out += escapeCodePoint(char);
    } else {
      out += `\\${char}`;
    }
  }
  return out;
}

function serializeIdent(value: string): string {
  if (value === "") {
    return "";
  }
  if (value === "-") {
    return "\\-";
  }
  const chars = [...value];
  let out = "";
  chars.forEach((char, index) => {
    if (index === 0 && isDigit(char)) {
      out += escapeCodePoint(char);
    } else if (index === 1 && chars[0] === "-" && isDigit(char)) {
      out += escapeCodePoint(char);
    } else {
      out += serializeName(char);
    }
  });
  return out;
}

function serializeUnit(unit: string): string {
  return /^[eE]/.test(unit) ? escapeCodePoint(unit[0]) + serializeName(unit.slice(1)) : serializeIdent(unit);
}

function serializeString(value: string): string {
  let out = '"';
  for (const char of value) {
    if (char === '"' || char === "\\") {
      out += `\\${char}`;
    } else if (/[\u0000-\u001f\u007f]/.test(char)) {
      out += `\\${(char.codePointAt(0) ?? 0).toString(16)} `;
    } else {
      out += char;
    }
  }
  return `${out}"`;
}

function serializeToken(token: Token): string {
  switch (token.kind) {
    case "ws":
      return " ";
    case "comment":
      return "/**/";
    case "ident":
      return serializeIdent(token.value);
    case "function":
      return `${serializeIdent(token.value)}(`;
    case "at":
      return `@${serializeIdent(token.value)}`;
    case "hash":
      return `#${serializeName(token.value)}`;
    case "string":
      return serializeString(token.value);
    case "url":
      return `url(${serializeString(token.value)})`;
    case "number":
      return token.value;
    case "percentage":
      return `${token.value}%`;
    case "dimension":
      return `${token.value}${serializeUnit(token.unit)}`;
    case "delim":
      return token.value === "\\" ? "" : token.value;
    case "colon":
      return ":";
    case "semicolon":
      return ";";
    case "comma":
      return ",";
    case "open-square":
      return "[";
    case "close-square":
      return "]";
    case "open-paren":
      return "(";
    case "close-paren":
      return ")";
    case "open-curly":
      return "{";
    case "close-curly":
      return "}";
    default:
      return "";
  }
}

function serializeTokens(tokens: Token[]): string {
  return tokens.map(serializeToken).join("").trim();
}

function balanced(tokens: Token[]): boolean {
  const stack: TokenKind[] = [];
  for (const token of tokens) {
    if (token.kind === "function" || token.kind === "open-paren") {
      stack.push("close-paren");
    } else if (token.kind === "open-square") {
      stack.push("close-square");
    } else if (token.kind === "open-curly") {
      stack.push("close-curly");
    } else if (token.kind === "close-paren" || token.kind === "close-square" || token.kind === "close-curly") {
      if (stack.pop() !== token.kind) {
        return false;
      }
    }
  }
  return stack.length === 0;
}

type Sanitizer = { issues: CssIssue[]; rules: number; source: string[] };

function report(state: Sanitizer, kind: CssIssueKind, line: number, excerpt: string): void {
  state.issues.push({ kind, message: MESSAGES[kind], line, excerpt: excerpt.slice(0, 120) });
}

function excerptOf(line: number, state: Sanitizer): string {
  return (state.source[line - 1] ?? "").trim();
}

function declarationOut(item: Declaration, state: Sanitizer, context: "image" | "font"): string | null {
  const name = item.name.toLowerCase();
  if (!balanced(item.value)) {
    report(state, "syntax", item.line, excerptOf(item.line, state));
    return null;
  }
  if (name === "behavior" || name === "-ms-behavior") {
    report(state, "behavior", item.line, excerptOf(item.line, state));
    return null;
  }
  if (name === "-moz-binding" || name === "binding") {
    report(state, "binding", item.line, excerptOf(item.line, state));
    return null;
  }
  if (protectedDeclaration(name, item.value) || reservedValue(name, item.value)) {
    report(state, "protected", item.line, excerptOf(item.line, state));
    return null;
  }
  const issue = valueIssue(item.value, context, name.startsWith("--"));
  if (issue !== null) {
    report(state, context === "font" && issue !== "script-scheme" ? "font-face" : issue, item.line, excerptOf(item.line, state));
    return null;
  }
  const value = serializeTokens(item.value);
  const property = name.startsWith("--") ? `--${serializeName(item.name.slice(2))}` : serializeIdent(item.name);
  return `${property}: ${value}${item.important ? " !important" : ""};`;
}

function itemsOut(items: Item[], state: Sanitizer, context: "image" | "font", depth: number): string[] {
  const out: string[] = [];
  for (const item of items) {
    if (item.kind === "declaration") {
      const line = declarationOut(item, state, context);
      if (line !== null) {
        out.push(line);
      }
    } else {
      const rule = ruleOut(item, state, depth + 1);
      if (rule !== null) {
        out.push(rule);
      }
    }
  }
  return out;
}

function ruleOut(item: StyleRule | AtRule, state: Sanitizer, depth: number): string | null {
  if (depth > 12) {
    report(state, "syntax", item.line, excerptOf(item.line, state));
    return null;
  }
  if (item.kind === "style") {
    const prelude = trimSpace(item.prelude);
    if (prelude.length === 0 || !balanced(prelude)) {
      report(state, "syntax", item.line, excerptOf(item.line, state));
      return null;
    }
    if (protectedSelector(prelude)) {
      report(state, "protected", item.line, excerptOf(item.line, state));
      return null;
    }
    if (selectorIssue(prelude)) {
      report(state, "sensitive-selector", item.line, excerptOf(item.line, state));
      return null;
    }
    const issue = valueIssue(prelude, "image", false);
    if (issue !== null) {
      report(state, issue, item.line, excerptOf(item.line, state));
      return null;
    }
    state.rules += 1;
    const body = itemsOut(item.items, state, "image", depth);
    return `${serializeTokens(prelude)} {\n${body.map((line) => `  ${line}`).join("\n")}\n}`;
  }
  const name = item.name;
  if (name === "charset") {
    return null;
  }
  if (name === "import") {
    report(state, "import", item.line, excerptOf(item.line, state));
    return null;
  }
  if (!ALLOWED_AT_RULES.has(name)) {
    report(state, "at-rule", item.line, excerptOf(item.line, state));
    return null;
  }
  const prelude = trimSpace(item.prelude);
  if (!balanced(prelude)) {
    report(state, "syntax", item.line, excerptOf(item.line, state));
    return null;
  }
  if (protectedSelector(prelude)) {
    report(state, "protected", item.line, excerptOf(item.line, state));
    return null;
  }
  if (selectorIssue(prelude)) {
    report(state, "sensitive-selector", item.line, excerptOf(item.line, state));
    return null;
  }
  const preludeIssue = valueIssue(prelude, "image", false);
  if (preludeIssue !== null) {
    report(state, preludeIssue, item.line, excerptOf(item.line, state));
    return null;
  }
  const head = `@${serializeIdent(name)}${prelude.length > 0 ? ` ${serializeTokens(prelude)}` : ""}`;
  if (item.items === null) {
    if (name === "layer") {
      state.rules += 1;
      return `${head};`;
    }
    report(state, "syntax", item.line, excerptOf(item.line, state));
    return null;
  }
  if (name === "font-face") {
    const sources = item.items.filter(
      (entry): entry is Declaration => entry.kind === "declaration" && entry.name.toLowerCase() === "src",
    );
    const external = sources.some((entry) => valueIssue(entry.value, "font", false) !== null);
    if (external || item.items.some((entry) => entry.kind !== "declaration")) {
      report(state, "font-face", item.line, excerptOf(item.line, state));
      return null;
    }
  }
  state.rules += 1;
  const context = name === "font-face" ? "font" : "image";
  const body =
    BLOCK_AT_RULES.has(name) || name === "keyframes" || name === "-webkit-keyframes"
      ? itemsOut(item.items, state, context, depth)
      : itemsOut(
          item.items.filter((entry) => entry.kind === "declaration"),
          state,
          context,
          depth,
        );
  return `${head} {\n${body.map((line) => `  ${line}`).join("\n")}\n}`;
}

function tooDeep(tokens: Token[]): Token | null {
  let depth = 0;
  for (const token of tokens) {
    if (token.kind === "open-paren" || token.kind === "function" || token.kind === "open-square" || token.kind === "open-curly") {
      depth += 1;
      if (depth > CSS_NESTING_MAX) {
        return token;
      }
    } else if ((token.kind === "close-paren" || token.kind === "close-square" || token.kind === "close-curly") && depth > 0) {
      depth -= 1;
    }
  }
  return null;
}

export function sanitizeUserCss(source: string, budget = CSS_BUDGET_BYTES): SanitizedCss {
  const bytes = cssBytes(source);
  const state: Sanitizer = { issues: [], rules: 0, source: source.split(/\r\n?|\n/) };
  if (bytes > budget) {
    report(state, "budget", 1, `${bytes} octets`);
    return { css: "", issues: state.issues, bytes, rules: 0 };
  }
  const tokens = tokenize(source);
  const deep = tooDeep(tokens);
  if (deep !== null) {
    report(state, "syntax", deep.line, excerptOf(deep.line, state));
    return { css: "", issues: state.issues, bytes, rules: 0 };
  }
  const items = new Parser(tokens).stylesheet();
  const out: string[] = [];
  for (const item of items) {
    if (item.kind === "declaration") {
      continue;
    }
    const rule = ruleOut(item, state, 0);
    if (rule !== null) {
      out.push(rule);
    }
  }
  const css = out.join("\n");
  return { css, issues: state.issues, bytes, rules: state.rules };
}

export type ThemeOrigin = { modId: string; version: string; author: string; description: string; sha256?: string };

export type UserTheme = { id: string; name: string; enabled: boolean; css: string; updatedAt: number; origin?: ThemeOrigin };

export type ThemeOutcome = { ok: true; themes: UserTheme[] } | { ok: false; error: string };

export function totalBytes(themes: readonly UserTheme[]): number {
  return themes.reduce((sum, theme) => sum + cssBytes(theme.css), 0);
}

export function themeName(raw: string): string {
  const cleaned = raw
    .trim()
    .replace(/\.css$/i, "")
    .replace(/[\u0000-\u001f\u007f<>]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  return [...(cleaned === "" ? "Thème sans nom" : cleaned)].slice(0, THEME_NAME_MAX).join("");
}

export function themeFileName(name: string): string {
  const slug = name
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 48);
  return `${slug === "" ? "theme" : slug}.css`;
}

function budgetError(bytes: number, budget: number): string {
  return `Plafond de ${Math.round(budget / 1024)} Ko dépassé : ${Math.ceil(bytes / 1024)} Ko au total.`;
}

export function addTheme(
  themes: readonly UserTheme[],
  theme: UserTheme,
  budget = CSS_BUDGET_BYTES,
): ThemeOutcome {
  if (themes.length >= THEMES_MAX) {
    return { ok: false, error: `${THEMES_MAX} thèmes au plus.` };
  }
  const total = totalBytes(themes) + cssBytes(theme.css);
  if (total > budget) {
    return { ok: false, error: budgetError(total, budget) };
  }
  return { ok: true, themes: [...themes, { ...theme, name: themeName(theme.name) }] };
}

export function replaceThemeCss(
  themes: readonly UserTheme[],
  id: string,
  css: string,
  now: number,
  budget = CSS_BUDGET_BYTES,
): ThemeOutcome {
  const others = themes.filter((theme) => theme.id !== id);
  const total = totalBytes(others) + cssBytes(css);
  if (total > budget) {
    return { ok: false, error: budgetError(total, budget) };
  }
  return { ok: true, themes: themes.map((theme) => (theme.id === id ? { ...theme, css, updatedAt: now } : theme)) };
}

export function toggleTheme(themes: readonly UserTheme[], id: string, enabled: boolean): UserTheme[] {
  return themes.map((theme) => (theme.id === id ? { ...theme, enabled } : theme));
}

export function renameTheme(themes: readonly UserTheme[], id: string, name: string): UserTheme[] {
  return themes.map((theme) => (theme.id === id ? { ...theme, name: themeName(name) } : theme));
}

export function removeTheme(themes: readonly UserTheme[], id: string): UserTheme[] {
  return themes.filter((theme) => theme.id !== id);
}

export function moveTheme(themes: readonly UserTheme[], id: string, delta: number): UserTheme[] {
  const index = themes.findIndex((theme) => theme.id === id);
  const target = index + delta;
  if (index < 0 || target < 0 || target >= themes.length) {
    return [...themes];
  }
  const next = [...themes];
  const [moved] = next.splice(index, 1);
  next.splice(target, 0, moved);
  return next;
}

export type Density = "compact" | "default" | "spacious";

export type GuidedTheme = {
  accent: string | null;
  backgroundMain: string | null;
  backgroundSidebar: string | null;
  backgroundPanels: string | null;
  font: string | null;
  radius: number | null;
  density: Density;
  cardOpacity: number;
  cardBlur: number;
  wallpaper: boolean;
};

export const DEFAULT_GUIDED: GuidedTheme = {
  accent: null,
  backgroundMain: null,
  backgroundSidebar: null,
  backgroundPanels: null,
  font: null,
  radius: null,
  density: "default",
  cardOpacity: 100,
  cardBlur: 12,
  wallpaper: false,
};

const DENSITY_SCALE: Readonly<Record<Density, number>> = { compact: 0.86, default: 1, spacious: 1.14 };

function hexColor(value: unknown): string | null {
  return typeof value === "string" && /^#[0-9a-f]{6}$/i.test(value) ? value.toLowerCase() : null;
}

export function safeFontName(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }
  const trimmed = value.trim();
  return trimmed !== "" && [...trimmed].length <= FONT_NAME_MAX && /^[\p{L}\p{N} _-]+$/u.test(trimmed) ? trimmed : null;
}

export function normalizeGuided(value: unknown): GuidedTheme {
  const raw = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  const number = (key: string, min: number, max: number, fallback: number): number => {
    const candidate = raw[key];
    return typeof candidate === "number" && Number.isFinite(candidate)
      ? Math.round(Math.min(Math.max(candidate, min), max))
      : fallback;
  };
  const radius = raw.radius;
  return {
    accent: hexColor(raw.accent),
    backgroundMain: hexColor(raw.backgroundMain),
    backgroundSidebar: hexColor(raw.backgroundSidebar),
    backgroundPanels: hexColor(raw.backgroundPanels),
    font: safeFontName(raw.font),
    radius:
      typeof radius === "number" && Number.isFinite(radius)
        ? Math.round(Math.min(Math.max(radius, RADIUS_MIN), RADIUS_MAX))
        : null,
    density: raw.density === "compact" || raw.density === "spacious" ? raw.density : "default",
    cardOpacity: number("cardOpacity", 40, 100, DEFAULT_GUIDED.cardOpacity),
    cardBlur: number("cardBlur", 0, 24, DEFAULT_GUIDED.cardBlur),
    wallpaper: raw.wallpaper === true,
  };
}

export function guidedActive(guided: GuidedTheme): boolean {
  return JSON.stringify(normalizeGuided(guided)) !== JSON.stringify(DEFAULT_GUIDED);
}

export function guidedCss(guided: GuidedTheme, accentVars: Readonly<Record<string, string>> | null): string {
  const lines: string[] = [];
  const set = (name: string, value: string) => lines.push(`  ${name}: ${value};`);
  if (guided.backgroundMain !== null) {
    set("--rcord-bg-primary", guided.backgroundMain);
    set("--rcord-surface-main", guided.backgroundMain);
  }
  if (guided.backgroundSidebar !== null) {
    set("--rcord-bg-secondary", guided.backgroundSidebar);
    set("--rcord-bg-secondary-alt", guided.backgroundSidebar);
    set("--rcord-surface-sidebar", guided.backgroundSidebar);
  }
  if (guided.backgroundPanels !== null) {
    set("--rcord-surface-raised", guided.backgroundPanels);
    set("--rcord-bg-floating", guided.backgroundPanels);
    set("--rcord-surface-glass", guided.backgroundPanels);
  }
  if (guided.font !== null) {
    set("--rcord-font-sans", `"${guided.font}", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`);
  }
  if (guided.radius !== null) {
    const r = guided.radius;
    set("--rcord-radius-xs", `${Math.round(r * 0.5)}px`);
    set("--rcord-radius-sm", `${Math.round(r * 0.75)}px`);
    set("--rcord-radius-md", `${r}px`);
    set("--rcord-radius-lg", `${Math.round(r * 1.5)}px`);
    set("--rcord-radius-xl", `${r * 2}px`);
  }
  if (guided.density !== "default") {
    set("--rcord-density", String(DENSITY_SCALE[guided.density]));
  }
  if (guided.cardOpacity !== 100) {
    set("--rcord-card-opacity", String(guided.cardOpacity / 100));
    set("--rcord-veil", `${guided.cardOpacity}%`);
  }
  if (guided.cardBlur !== DEFAULT_GUIDED.cardBlur) {
    set("--rcord-blur", `${guided.cardBlur}px`);
  }
  const blocks: string[] = [];
  if (lines.length > 0) {
    blocks.push(`:root {\n${lines.join("\n")}\n}`);
  }
  if (accentVars !== null) {
    const accent = Object.entries(accentVars)
      .filter(([name, value]) => /^--rcord-[a-z0-9-]+$/.test(name) && !/[;{}<>\\]/.test(value))
      .map(([name, value]) => `  ${name}: ${value} !important;`);
    if (accent.length > 0) {
      blocks.push(`:root:root {\n${accent.join("\n")}\n}`);
    }
  }
  return blocks.join("\n");
}

export function compileThemes(guidedText: string, themes: readonly UserTheme[]): { css: string; issues: number } {
  const parts: string[] = [];
  let issues = 0;
  if (guidedText !== "") {
    parts.push(guidedText);
  }
  for (const theme of themes) {
    if (!theme.enabled) {
      continue;
    }
    const clean = sanitizeUserCss(theme.css);
    issues += clean.issues.length;
    if (clean.css !== "") {
      parts.push(clean.css);
    }
  }
  return { css: parts.join("\n"), issues };
}

export function wallpaperIssue(file: { size: number; type: string }): string | null {
  if (!WALLPAPER_TYPES.includes(file.type)) {
    return "Image PNG, JPEG ou WebP seulement.";
  }
  if (file.size > WALLPAPER_MAX_BYTES) {
    return "Image de 5 Mo au plus.";
  }
  if (file.size === 0) {
    return "Fichier vide.";
  }
  return null;
}

export function sniffWallpaper(bytes: Uint8Array): string | null {
  if (bytes.length >= 8 && bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47) {
    return "image/png";
  }
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) {
    return "image/jpeg";
  }
  if (
    bytes.length >= 12 &&
    String.fromCharCode(bytes[0], bytes[1], bytes[2], bytes[3]) === "RIFF" &&
    String.fromCharCode(bytes[8], bytes[9], bytes[10], bytes[11]) === "WEBP"
  ) {
    return "image/webp";
  }
  return null;
}
