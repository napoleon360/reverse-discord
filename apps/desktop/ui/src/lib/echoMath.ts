export type CalcResult = { ok: true; value: number } | { ok: false; error: string };

export type UnitFamily = "length" | "mass" | "temperature" | "data" | "speed";

export type Conversion =
  | { ok: true; kind: "unit"; family: UnitFamily; value: number; result: number; from: string; to: string }
  | { ok: false; error: string };

export type ZoneConversion =
  | { ok: true; seconds: number; fromZone: string; toZone: string; shown: string; source: string }
  | { ok: false; error: string };

type Token =
  | { kind: "number"; value: number }
  | { kind: "name"; value: string }
  | { kind: "op"; value: string };

export const CALC_MAX_CHARS = 200;
export const CALC_MAX_DEPTH = 40;

const FUNCTIONS: Readonly<Record<string, (value: number) => number>> = {
  sqrt: Math.sqrt,
  abs: Math.abs,
  round: Math.round,
};

const CONSTANTS: Readonly<Record<string, number>> = { pi: Math.PI, e: Math.E };

const ALIASES: Readonly<Record<string, string>> = { "×": "*", "÷": "/", "−": "-", "·": "*" };

class CalcError extends Error {}

function tokenize(source: string): Token[] {
  const tokens: Token[] = [];
  let index = 0;
  while (index < source.length) {
    const character = source[index];
    if (/\s/.test(character)) {
      index += 1;
      continue;
    }
    if (source.startsWith("**", index)) {
      tokens.push({ kind: "op", value: "^" });
      index += 2;
      continue;
    }
    if (/[0-9.,]/.test(character)) {
      const found = /^(\d+(?:[.,]\d*)?|[.,]\d+)(?:e[+-]?\d+)?/i.exec(source.slice(index));
      if (found === null) {
        throw new CalcError(`Nombre illisible à la position ${index + 1}.`);
      }
      const value = Number(found[0].replace(",", "."));
      if (!Number.isFinite(value)) {
        throw new CalcError("Nombre trop grand.");
      }
      tokens.push({ kind: "number", value });
      index += found[0].length;
      continue;
    }
    if (/[a-z]/i.test(character)) {
      const found = /^[a-z]+/i.exec(source.slice(index));
      const name = (found?.[0] ?? character).toLowerCase();
      tokens.push({ kind: "name", value: name });
      index += name.length;
      continue;
    }
    const operator = ALIASES[character] ?? character;
    if ("+-*/^%()".includes(operator)) {
      tokens.push({ kind: "op", value: operator });
      index += 1;
      continue;
    }
    throw new CalcError(`Caractère non autorisé : « ${character} ».`);
  }
  return tokens;
}

class Parser {
  tokens: Token[];
  position = 0;
  depth = 0;

  constructor(tokens: Token[]) {
    this.tokens = tokens;
  }

  peek(): Token | undefined {
    return this.tokens[this.position];
  }

  takeOp(...ops: string[]): string | null {
    const token = this.peek();
    if (token?.kind === "op" && ops.includes(token.value)) {
      this.position += 1;
      return token.value;
    }
    return null;
  }

  enter(): void {
    this.depth += 1;
    if (this.depth > CALC_MAX_DEPTH) {
      throw new CalcError("Expression trop imbriquée.");
    }
  }

  expression(): number {
    this.enter();
    let value = this.term();
    for (let op = this.takeOp("+", "-"); op !== null; op = this.takeOp("+", "-")) {
      const right = this.term();
      value = op === "+" ? value + right : value - right;
    }
    this.depth -= 1;
    return value;
  }

  term(): number {
    let value = this.unary();
    for (let op = this.takeOp("*", "/", "%"); op !== null; op = this.takeOp("*", "/", "%")) {
      const right = this.unary();
      if ((op === "/" || op === "%") && right === 0) {
        throw new CalcError("Division par zéro impossible.");
      }
      value = op === "*" ? value * right : op === "/" ? value / right : value % right;
    }
    return value;
  }

  power(): number {
    const base = this.primary();
    if (this.takeOp("^") === null) {
      return base;
    }
    this.enter();
    const exponent = this.unary();
    this.depth -= 1;
    return base ** exponent;
  }

  unary(): number {
    const sign = this.takeOp("+", "-");
    if (sign === null) {
      return this.power();
    }
    this.enter();
    const value = this.unary();
    this.depth -= 1;
    return sign === "-" ? -value : value;
  }

  primary(): number {
    const token = this.peek();
    if (token === undefined) {
      throw new CalcError("Expression incomplète.");
    }
    if (token.kind === "number") {
      this.position += 1;
      return token.value;
    }
    if (token.kind === "name") {
      this.position += 1;
      const constant = CONSTANTS[token.value];
      if (constant !== undefined) {
        return constant;
      }
      const apply = FUNCTIONS[token.value];
      if (apply === undefined) {
        throw new CalcError(`Fonction inconnue : ${token.value}. Disponibles : sqrt, abs, round.`);
      }
      if (this.takeOp("(") === null) {
        throw new CalcError(`${token.value} s'écrit avec des parenthèses : ${token.value}(…).`);
      }
      const argument = this.expression();
      if (this.takeOp(")") === null) {
        throw new CalcError("Parenthèse fermante manquante.");
      }
      if (token.value === "sqrt" && argument < 0) {
        throw new CalcError("Racine carrée d'un nombre négatif impossible.");
      }
      return apply(argument);
    }
    if (this.takeOp("(") !== null) {
      const value = this.expression();
      if (this.takeOp(")") === null) {
        throw new CalcError("Parenthèse fermante manquante.");
      }
      return value;
    }
    throw new CalcError(`Opérateur inattendu : « ${token.value} ».`);
  }
}

export function calculate(source: string): CalcResult {
  const text = source.trim();
  if (text === "") {
    return { ok: false, error: "Usage : /calc <expression>, par exemple /calc (2 + 3) * 4^2." };
  }
  if (text.length > CALC_MAX_CHARS) {
    return { ok: false, error: `Expression limitée à ${CALC_MAX_CHARS} caractères.` };
  }
  try {
    const parser = new Parser(tokenize(text));
    const value = parser.expression();
    if (parser.position < parser.tokens.length) {
      const extra = parser.tokens[parser.position];
      return { ok: false, error: `Élément inattendu : « ${String(extra.value)} ».` };
    }
    if (!Number.isFinite(value)) {
      return { ok: false, error: "Résultat hors limites." };
    }
    return { ok: true, value: Object.is(value, -0) ? 0 : value };
  } catch (failure) {
    return { ok: false, error: failure instanceof CalcError ? failure.message : "Expression illisible." };
  }
}

export function formatNumber(value: number, locale: string): string {
  const magnitude = Math.abs(value);
  if (magnitude !== 0 && (magnitude >= 1e15 || magnitude < 1e-6)) {
    return value.toExponential(6).replace(/\.?0+e/, "e");
  }
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 8 }).format(value);
}

type Unit = { family: UnitFamily; label: string; factor: number };

const UNITS: Readonly<Record<string, Unit>> = {
  mm: { family: "length", label: "mm", factor: 0.001 },
  cm: { family: "length", label: "cm", factor: 0.01 },
  m: { family: "length", label: "m", factor: 1 },
  km: { family: "length", label: "km", factor: 1000 },
  in: { family: "length", label: "po", factor: 0.0254 },
  po: { family: "length", label: "po", factor: 0.0254 },
  ft: { family: "length", label: "pi", factor: 0.3048 },
  pi: { family: "length", label: "pi", factor: 0.3048 },
  yd: { family: "length", label: "yd", factor: 0.9144 },
  mi: { family: "length", label: "mi", factor: 1609.344 },
  mg: { family: "mass", label: "mg", factor: 0.000001 },
  g: { family: "mass", label: "g", factor: 0.001 },
  kg: { family: "mass", label: "kg", factor: 1 },
  t: { family: "mass", label: "t", factor: 1000 },
  oz: { family: "mass", label: "oz", factor: 0.028349523125 },
  lb: { family: "mass", label: "lb", factor: 0.45359237 },
  lbs: { family: "mass", label: "lb", factor: 0.45359237 },
  c: { family: "temperature", label: "°C", factor: 1 },
  f: { family: "temperature", label: "°F", factor: 1 },
  k: { family: "temperature", label: "K", factor: 1 },
  bit: { family: "data", label: "bit", factor: 0.125 },
  o: { family: "data", label: "o", factor: 1 },
  b: { family: "data", label: "o", factor: 1 },
  ko: { family: "data", label: "Ko", factor: 1e3 },
  kb: { family: "data", label: "Ko", factor: 1e3 },
  mo: { family: "data", label: "Mo", factor: 1e6 },
  mb: { family: "data", label: "Mo", factor: 1e6 },
  go: { family: "data", label: "Go", factor: 1e9 },
  gb: { family: "data", label: "Go", factor: 1e9 },
  to: { family: "data", label: "To", factor: 1e12 },
  tb: { family: "data", label: "To", factor: 1e12 },
  kio: { family: "data", label: "Kio", factor: 1024 },
  kib: { family: "data", label: "Kio", factor: 1024 },
  mio: { family: "data", label: "Mio", factor: 1024 ** 2 },
  mib: { family: "data", label: "Mio", factor: 1024 ** 2 },
  gio: { family: "data", label: "Gio", factor: 1024 ** 3 },
  gib: { family: "data", label: "Gio", factor: 1024 ** 3 },
  tio: { family: "data", label: "Tio", factor: 1024 ** 4 },
  tib: { family: "data", label: "Tio", factor: 1024 ** 4 },
  "m/s": { family: "speed", label: "m/s", factor: 1 },
  "km/h": { family: "speed", label: "km/h", factor: 1 / 3.6 },
  kmh: { family: "speed", label: "km/h", factor: 1 / 3.6 },
  mph: { family: "speed", label: "mph", factor: 0.44704 },
  kn: { family: "speed", label: "nœud", factor: 1852 / 3600 },
  kt: { family: "speed", label: "nœud", factor: 1852 / 3600 },
  noeud: { family: "speed", label: "nœud", factor: 1852 / 3600 },
  noeuds: { family: "speed", label: "nœud", factor: 1852 / 3600 },
};

const FAMILY_LABELS: Readonly<Record<UnitFamily, string>> = {
  length: "longueur",
  mass: "masse",
  temperature: "température",
  data: "données",
  speed: "vitesse",
};

function unitKey(raw: string): string {
  return raw
    .trim()
    .toLowerCase()
    .replace(/œ/g, "oe")
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/^°/, "")
    .replace(/^deg/, "");
}

function toKelvin(value: number, unit: string): number {
  if (unit === "c") {
    return value + 273.15;
  }
  if (unit === "f") {
    return (value - 32) * (5 / 9) + 273.15;
  }
  return value;
}

function fromKelvin(value: number, unit: string): number {
  if (unit === "c") {
    return value - 273.15;
  }
  if (unit === "f") {
    return (value - 273.15) * (9 / 5) + 32;
  }
  return value;
}

export function convertUnits(rawValue: string, rawFrom: string, rawTo: string): Conversion {
  const value = Number(rawValue.trim().replace(",", "."));
  if (rawValue.trim() === "" || !Number.isFinite(value)) {
    return { ok: false, error: "Valeur illisible : /convert 12 km mi, /convert 20 c f ou /convert 3 go mio." };
  }
  const fromKey = unitKey(rawFrom);
  const toKey = unitKey(rawTo);
  const from = UNITS[fromKey];
  const to = UNITS[toKey];
  if (from === undefined || to === undefined) {
    return { ok: false, error: `Unité inconnue : ${from === undefined ? rawFrom : rawTo}.` };
  }
  if (from.family !== to.family) {
    return { ok: false, error: `Impossible de convertir une ${FAMILY_LABELS[from.family]} en ${FAMILY_LABELS[to.family]}.` };
  }
  const result = from.family === "temperature"
    ? fromKelvin(toKelvin(value, fromKey), toKey)
    : (value * from.factor) / to.factor;
  if (from.family === "temperature" && toKelvin(value, fromKey) < 0) {
    return { ok: false, error: "Température sous le zéro absolu." };
  }
  if (!Number.isFinite(result)) {
    return { ok: false, error: "Résultat hors limites." };
  }
  return { ok: true, kind: "unit", family: from.family, value, result, from: from.label, to: to.label };
}

export function zoneName(raw: string, localZone: string): string | null {
  const key = raw.trim();
  const lowered = key.toLowerCase();
  if (lowered === "local" || lowered === "ici") {
    return localZone;
  }
  const candidate = lowered === "utc" || lowered === "gmt" || lowered === "z" ? "UTC" : key;
  try {
    return new Intl.DateTimeFormat("en-US", { timeZone: candidate }).resolvedOptions().timeZone;
  } catch {
    return null;
  }
}

function zoneOffsetMs(instant: number, zone: string): number {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone: zone,
    hourCycle: "h23",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).formatToParts(new Date(instant));
  const read = (type: Intl.DateTimeFormatPartTypes): number => Number(parts.find((part) => part.type === type)?.value ?? 0);
  const asUtc = Date.UTC(read("year"), read("month") - 1, read("day"), read("hour"), read("minute"), read("second"));
  return asUtc - Math.floor(instant / 1000) * 1000;
}

function wallParts(instant: number, zone: string): { year: number; month: number; day: number } {
  const parts = new Intl.DateTimeFormat("en-US", { timeZone: zone, year: "numeric", month: "2-digit", day: "2-digit" }).formatToParts(new Date(instant));
  const read = (type: Intl.DateTimeFormatPartTypes): number => Number(parts.find((part) => part.type === type)?.value ?? 0);
  return { year: read("year"), month: read("month"), day: read("day") };
}

export function wallClockToUnix(wall: string, zone: string, now: number): number | null {
  const full = /^(\d{4})-(\d{2})-(\d{2})[T@ ](\d{1,2})[:h](\d{2})$/i.exec(wall.trim());
  const short = /^(\d{1,2})[:h](\d{2})$/i.exec(wall.trim());
  let year: number;
  let month: number;
  let day: number;
  let hour: number;
  let minute: number;
  if (full !== null) {
    [year, month, day, hour, minute] = full.slice(1).map(Number);
  } else if (short !== null) {
    ({ year, month, day } = wallParts(now, zone));
    [hour, minute] = short.slice(1).map(Number);
  } else {
    return null;
  }
  if (month < 1 || month > 12 || day < 1 || day > 31 || hour > 23 || minute > 59) {
    return null;
  }
  const guess = Date.UTC(year, month - 1, day, hour, minute);
  let instant = guess - zoneOffsetMs(guess, zone);
  instant = guess - zoneOffsetMs(instant, zone);
  return Number.isFinite(instant) ? Math.floor(instant / 1000) : null;
}

export function convertZone(wall: string, rawFrom: string, rawTo: string, now: number, locale: string, localZone: string): ZoneConversion {
  const fromZone = zoneName(rawFrom, localZone);
  const toZone = zoneName(rawTo, localZone);
  if (fromZone === null || toZone === null) {
    return { ok: false, error: `Fuseau inconnu : ${fromZone === null ? rawFrom : rawTo}. Exemples : Europe/Paris, America/New_York, UTC, local.` };
  }
  const seconds = wallClockToUnix(wall, fromZone, now);
  if (seconds === null) {
    return { ok: false, error: "Heure illisible : 18:30 ou 2026-12-01T18:30." };
  }
  const pattern: Intl.DateTimeFormatOptions = { weekday: "long", day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" };
  const shown = new Intl.DateTimeFormat(locale, { ...pattern, timeZone: toZone }).format(new Date(seconds * 1000));
  const source = new Intl.DateTimeFormat(locale, { ...pattern, timeZone: fromZone }).format(new Date(seconds * 1000));
  return { ok: true, seconds, fromZone, toZone, shown, source };
}

export function looksLikeClock(raw: string): boolean {
  return /^(\d{4}-\d{2}-\d{2}[T@ ])?\d{1,2}[:h]\d{2}$/i.test(raw.trim());
}
