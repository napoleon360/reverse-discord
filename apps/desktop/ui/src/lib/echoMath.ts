export type CalcResult = { ok: true; value: number } | { ok: false; error: string };

export type UnitFamily = "length" | "mass" | "temperature" | "data" | "rate" | "speed" | "volume" | "area" | "duration" | "energy" | "pressure" | "angle";

export type Conversion =
  | { ok: true; kind: "unit"; family: UnitFamily; value: number; result: number; from: string; to: string }
  | { ok: false; error: string };

export type MoneyConversion =
  | { ok: true; value: number; result: number; from: string; to: string; rate: number; fixed: boolean; peg: boolean; ratedAt: number | null }
  | { ok: false; error: string };

export type UserRates = Readonly<Record<string, { rate: number; at: number }>>;

export type ZoneConversion =
  | { ok: true; seconds: number; fromZone: string; toZone: string; shown: string; source: string }
  | { ok: false; error: string };

export type WhenResult = { ok: true; at: number; used: number } | { ok: false; error: string };

export type ClockLine = { zone: string; time: string; date: string; offset: string; note: string | null };

type Token =
  | { kind: "number"; value: number }
  | { kind: "name"; value: string }
  | { kind: "op"; value: string };

export const CALC_MAX_CHARS = 200;
export const CALC_MAX_DEPTH = 40;
export const FACTORIAL_MAX = 170;
export const WHEN_MIN_SECS = 60;
export const WHEN_MAX_SECS = 365 * 86_400;

function roundHalfAway(value: number): number {
  return Math.sign(value) * Math.round(Math.abs(value));
}

const UNARY = new Map<string, (value: number) => number>([
  ["sqrt", Math.sqrt],
  ["cbrt", Math.cbrt],
  ["abs", Math.abs],
  ["round", roundHalfAway],
  ["floor", Math.floor],
  ["ceil", Math.ceil],
  ["trunc", Math.trunc],
  ["sin", Math.sin],
  ["cos", Math.cos],
  ["tan", Math.tan],
  ["asin", Math.asin],
  ["acos", Math.acos],
  ["atan", Math.atan],
  ["ln", Math.log],
  ["log", Math.log10],
  ["log2", Math.log2],
  ["exp", Math.exp],
]);

const VARIADIC = new Map<string, (values: number[]) => number>([
  ["min", (values) => Math.min(...values)],
  ["max", (values) => Math.max(...values)],
]);

const CONSTANTS = new Map<string, number>([
  ["pi", Math.PI],
  ["e", Math.E],
  ["tau", Math.PI * 2],
]);

const FUNCTION_NAMES = [...UNARY.keys(), ...VARIADIC.keys()].join(", ");

const ALIASES: ReadonlyMap<string, string> = new Map([
  ["×", "*"],
  ["÷", "/"],
  ["−", "-"],
  ["·", "*"],
]);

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
    if (/[0-9.]/.test(character) || (character === "," && /\d/.test(source[index + 1] ?? "") && tokens.at(-1)?.kind !== "number")) {
      const found = /^(\d+(?:\.\d*|,\d+)?|[.,]\d+)(?:e[+-]?\d+)?/i.exec(source.slice(index));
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
    if (character === "," || character === ";") {
      tokens.push({ kind: "op", value: "," });
      index += 1;
      continue;
    }
    if (/[a-z]/i.test(character)) {
      const found = /^[a-z][a-z0-9]*/i.exec(source.slice(index));
      const name = (found?.[0] ?? character).toLowerCase();
      tokens.push({ kind: "name", value: name });
      index += name.length;
      continue;
    }
    const operator = ALIASES.get(character) ?? character;
    if ("+-*/^%()!".includes(operator)) {
      tokens.push({ kind: "op", value: operator });
      index += 1;
      continue;
    }
    throw new CalcError(`Caractère non autorisé : « ${character} ».`);
  }
  return tokens;
}

function factorial(value: number): number {
  if (!Number.isInteger(value) || value < 0) {
    throw new CalcError("La factorielle ne s'applique qu'aux entiers positifs.");
  }
  if (value > FACTORIAL_MAX) {
    throw new CalcError(`Factorielle limitée à ${FACTORIAL_MAX}!.`);
  }
  let result = 1;
  for (let step = 2; step <= value; step += 1) {
    result *= step;
  }
  return result;
}

class Parser {
  tokens: Token[];
  position = 0;
  depth = 0;

  constructor(tokens: Token[]) {
    this.tokens = tokens;
  }

  peek(offset = 0): Token | undefined {
    return this.tokens[this.position + offset];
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

  percentFollows(): boolean {
    const next = this.peek(1);
    return next === undefined || (next.kind === "op" && "+-*/^),".includes(next.value));
  }

  term(): number {
    let value = this.unary();
    for (;;) {
      const token = this.peek();
      if (token?.kind !== "op" || !"*/%".includes(token.value)) {
        return value;
      }
      if (token.value === "%" && this.percentFollows()) {
        return value;
      }
      this.position += 1;
      const right = this.unary();
      if ((token.value === "/" || token.value === "%") && right === 0) {
        throw new CalcError("Division par zéro impossible.");
      }
      value = token.value === "*" ? value * right : token.value === "/" ? value / right : value % right;
    }
  }

  power(): number {
    const base = this.postfix();
    if (this.takeOp("^") === null) {
      return base;
    }
    this.enter();
    const exponent = this.unary();
    this.depth -= 1;
    return base ** exponent;
  }

  postfix(): number {
    let value = this.primary();
    for (;;) {
      if (this.takeOp("!") !== null) {
        value = factorial(value);
        continue;
      }
      const token = this.peek();
      if (token?.kind === "op" && token.value === "%" && this.percentFollows()) {
        this.position += 1;
        value /= 100;
        continue;
      }
      return value;
    }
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

  arguments(name: string): number[] {
    if (this.takeOp("(") === null) {
      throw new CalcError(`${name} s'écrit avec des parenthèses : ${name}(…).`);
    }
    const values = [this.expression()];
    while (this.takeOp(",") !== null) {
      values.push(this.expression());
      if (values.length > 50) {
        throw new CalcError("50 arguments au plus.");
      }
    }
    if (this.takeOp(")") === null) {
      throw new CalcError("Parenthèse fermante manquante.");
    }
    return values;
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
      const constant = CONSTANTS.get(token.value);
      if (constant !== undefined) {
        return constant;
      }
      const single = UNARY.get(token.value);
      const several = VARIADIC.get(token.value);
      if (single === undefined && several === undefined) {
        throw new CalcError(`Fonction inconnue : ${token.value}. Disponibles : ${FUNCTION_NAMES}.`);
      }
      const values = this.arguments(token.value);
      if (several !== undefined) {
        return several(values);
      }
      if (values.length !== 1 || single === undefined) {
        throw new CalcError(`${token.value} prend un seul argument.`);
      }
      const [argument] = values;
      if (token.value === "sqrt" && argument < 0) {
        throw new CalcError("Racine carrée d'un nombre négatif impossible.");
      }
      if ((token.value === "ln" || token.value === "log" || token.value === "log2") && argument <= 0) {
        throw new CalcError("Le logarithme ne s'applique qu'aux nombres positifs.");
      }
      if ((token.value === "asin" || token.value === "acos") && Math.abs(argument) > 1) {
        throw new CalcError(`${token.value} attend une valeur entre -1 et 1.`);
      }
      return single(argument);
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

export function precisionNote(value: number): string | null {
  return Math.abs(value) > Number.MAX_SAFE_INTEGER ? "Au-delà de 2^53, le résultat est arrondi : les derniers chiffres peuvent être approximatifs." : null;
}

export function formatNumber(value: number, locale: string): string {
  const magnitude = Math.abs(value);
  if (magnitude !== 0 && (magnitude >= 1e15 || magnitude < 1e-6)) {
    return value.toExponential(6).replace(/\.?0+e/, "e");
  }
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 8 }).format(value);
}

type Unit = { family: UnitFamily; label: string; factor: number };

const unit = (family: UnitFamily, label: string, factor: number): Unit => ({ family, label, factor });

const LENGTH = (label: string, factor: number): Unit => unit("length", label, factor);
const MASS = (label: string, factor: number): Unit => unit("mass", label, factor);
const DATA = (label: string, factor: number): Unit => unit("data", label, factor);
const RATE = (label: string, factor: number): Unit => unit("rate", label, factor);
const SPEED = (label: string, factor: number): Unit => unit("speed", label, factor);
const VOLUME = (label: string, factor: number): Unit => unit("volume", label, factor);
const AREA = (label: string, factor: number): Unit => unit("area", label, factor);
const DURATION = (label: string, factor: number): Unit => unit("duration", label, factor);
const ENERGY = (label: string, factor: number): Unit => unit("energy", label, factor);
const PRESSURE = (label: string, factor: number): Unit => unit("pressure", label, factor);
const ANGLE = (label: string, factor: number): Unit => unit("angle", label, factor);

const UNIT_ENTRIES: ReadonlyArray<readonly [string, Unit]> = [
  ["mm", LENGTH("mm", 0.001)],
  ["cm", LENGTH("cm", 0.01)],
  ["dm", LENGTH("dm", 0.1)],
  ["m", LENGTH("m", 1)],
  ["km", LENGTH("km", 1000)],
  ["um", LENGTH("µm", 1e-6)],
  ["µm", LENGTH("µm", 1e-6)],
  ["nm", LENGTH("nm", 1e-9)],
  ["in", LENGTH("po", 0.0254)],
  ["po", LENGTH("po", 0.0254)],
  ["pouce", LENGTH("po", 0.0254)],
  ["pouces", LENGTH("po", 0.0254)],
  ["ft", LENGTH("pi", 0.3048)],
  ["pi", LENGTH("pi", 0.3048)],
  ["pied", LENGTH("pi", 0.3048)],
  ["pieds", LENGTH("pi", 0.3048)],
  ["yd", LENGTH("yd", 0.9144)],
  ["mi", LENGTH("mi", 1609.344)],
  ["mile", LENGTH("mi", 1609.344)],
  ["miles", LENGTH("mi", 1609.344)],
  ["nmi", LENGTH("mille marin", 1852)],
  ["mg", MASS("mg", 0.000001)],
  ["g", MASS("g", 0.001)],
  ["kg", MASS("kg", 1)],
  ["t", MASS("t", 1000)],
  ["tonne", MASS("t", 1000)],
  ["tonnes", MASS("t", 1000)],
  ["oz", MASS("oz", 0.028349523125)],
  ["lb", MASS("lb", 0.45359237)],
  ["lbs", MASS("lb", 0.45359237)],
  ["st", MASS("st", 6.35029318)],
  ["c", unit("temperature", "°C", 1)],
  ["celsius", unit("temperature", "°C", 1)],
  ["f", unit("temperature", "°F", 1)],
  ["fahrenheit", unit("temperature", "°F", 1)],
  ["k", unit("temperature", "K", 1)],
  ["kelvin", unit("temperature", "K", 1)],
  ["bit", DATA("bit", 0.125)],
  ["bits", DATA("bit", 0.125)],
  ["kbit", DATA("kbit", 125)],
  ["mbit", DATA("Mbit", 125_000)],
  ["gbit", DATA("Gbit", 125_000_000)],
  ["tbit", DATA("Tbit", 125_000_000_000)],
  ["o", DATA("o", 1)],
  ["b", DATA("o", 1)],
  ["octet", DATA("o", 1)],
  ["octets", DATA("o", 1)],
  ["ko", DATA("Ko", 1e3)],
  ["kb", DATA("Ko", 1e3)],
  ["mo", DATA("Mo", 1e6)],
  ["mb", DATA("Mo", 1e6)],
  ["go", DATA("Go", 1e9)],
  ["gb", DATA("Go", 1e9)],
  ["to", DATA("To", 1e12)],
  ["tb", DATA("To", 1e12)],
  ["kio", DATA("Kio", 1024)],
  ["kib", DATA("Kio", 1024)],
  ["mio", DATA("Mio", 1024 ** 2)],
  ["mib", DATA("Mio", 1024 ** 2)],
  ["gio", DATA("Gio", 1024 ** 3)],
  ["gib", DATA("Gio", 1024 ** 3)],
  ["tio", DATA("Tio", 1024 ** 4)],
  ["tib", DATA("Tio", 1024 ** 4)],
  ["bps", RATE("bit/s", 1)],
  ["bit/s", RATE("bit/s", 1)],
  ["kbps", RATE("kbit/s", 1e3)],
  ["kbit/s", RATE("kbit/s", 1e3)],
  ["mbps", RATE("Mbit/s", 1e6)],
  ["mbit/s", RATE("Mbit/s", 1e6)],
  ["gbps", RATE("Gbit/s", 1e9)],
  ["gbit/s", RATE("Gbit/s", 1e9)],
  ["ko/s", RATE("Ko/s", 8e3)],
  ["mo/s", RATE("Mo/s", 8e6)],
  ["go/s", RATE("Go/s", 8e9)],
  ["m/s", SPEED("m/s", 1)],
  ["km/h", SPEED("km/h", 1 / 3.6)],
  ["kmh", SPEED("km/h", 1 / 3.6)],
  ["mph", SPEED("mph", 0.44704)],
  ["kn", SPEED("nœud", 1852 / 3600)],
  ["kt", SPEED("nœud", 1852 / 3600)],
  ["noeud", SPEED("nœud", 1852 / 3600)],
  ["noeuds", SPEED("nœud", 1852 / 3600)],
  ["ml", VOLUME("ml", 0.001)],
  ["cl", VOLUME("cl", 0.01)],
  ["dl", VOLUME("dl", 0.1)],
  ["l", VOLUME("l", 1)],
  ["litre", VOLUME("l", 1)],
  ["litres", VOLUME("l", 1)],
  ["m3", VOLUME("m³", 1000)],
  ["cm3", VOLUME("cm³", 0.001)],
  ["gal", VOLUME("gal US", 3.785411784)],
  ["gallon", VOLUME("gal US", 3.785411784)],
  ["qt", VOLUME("qt US", 0.946352946)],
  ["pt", VOLUME("pt US", 0.473176473)],
  ["floz", VOLUME("fl oz US", 0.0295735295625)],
  ["cup", VOLUME("tasse US", 0.2365882365)],
  ["tasse", VOLUME("tasse US", 0.2365882365)],
  ["cs", VOLUME("c. à s.", 0.015)],
  ["tbsp", VOLUME("c. à s.", 0.015)],
  ["cc", VOLUME("c. à c.", 0.005)],
  ["tsp", VOLUME("c. à c.", 0.005)],
  ["mm2", AREA("mm²", 1e-6)],
  ["cm2", AREA("cm²", 1e-4)],
  ["m2", AREA("m²", 1)],
  ["km2", AREA("km²", 1e6)],
  ["a", AREA("a", 100)],
  ["are", AREA("a", 100)],
  ["ha", AREA("ha", 1e4)],
  ["hectare", AREA("ha", 1e4)],
  ["hectares", AREA("ha", 1e4)],
  ["acre", AREA("acre", 4046.8564224)],
  ["acres", AREA("acre", 4046.8564224)],
  ["ft2", AREA("pi²", 0.09290304)],
  ["in2", AREA("po²", 0.00064516)],
  ["mi2", AREA("mi²", 2589988.110336)],
  ["ms", DURATION("ms", 0.001)],
  ["s", DURATION("s", 1)],
  ["sec", DURATION("s", 1)],
  ["seconde", DURATION("s", 1)],
  ["secondes", DURATION("s", 1)],
  ["m", DURATION("min", 60)],
  ["min", DURATION("min", 60)],
  ["minute", DURATION("min", 60)],
  ["minutes", DURATION("min", 60)],
  ["h", DURATION("h", 3600)],
  ["heure", DURATION("h", 3600)],
  ["heures", DURATION("h", 3600)],
  ["j", DURATION("j", 86_400)],
  ["d", DURATION("j", 86_400)],
  ["jour", DURATION("j", 86_400)],
  ["jours", DURATION("j", 86_400)],
  ["sem", DURATION("sem.", 604_800)],
  ["semaine", DURATION("sem.", 604_800)],
  ["semaines", DURATION("sem.", 604_800)],
  ["w", DURATION("sem.", 604_800)],
  ["mois", DURATION("mois", 2_629_746)],
  ["an", DURATION("an", 31_556_952)],
  ["ans", DURATION("an", 31_556_952)],
  ["annee", DURATION("an", 31_556_952)],
  ["annees", DURATION("an", 31_556_952)],
  ["a", DURATION("an", 31_556_952)],
  ["y", DURATION("an", 31_556_952)],
  ["j", ENERGY("J", 1)],
  ["joule", ENERGY("J", 1)],
  ["kj", ENERGY("kJ", 1e3)],
  ["cal", ENERGY("cal", 4.184)],
  ["kcal", ENERGY("kcal", 4184)],
  ["wh", ENERGY("Wh", 3600)],
  ["kwh", ENERGY("kWh", 3.6e6)],
  ["pa", PRESSURE("Pa", 1)],
  ["hpa", PRESSURE("hPa", 100)],
  ["kpa", PRESSURE("kPa", 1000)],
  ["bar", PRESSURE("bar", 1e5)],
  ["mbar", PRESSURE("mbar", 100)],
  ["atm", PRESSURE("atm", 101_325)],
  ["psi", PRESSURE("psi", 6894.757293168)],
  ["mmhg", PRESSURE("mmHg", 133.322387415)],
  ["deg", ANGLE("°", Math.PI / 180)],
  ["degre", ANGLE("°", Math.PI / 180)],
  ["degres", ANGLE("°", Math.PI / 180)],
  ["°", ANGLE("°", Math.PI / 180)],
  ["rad", ANGLE("rad", 1)],
  ["grad", ANGLE("grad", Math.PI / 200)],
  ["tr", ANGLE("tour", Math.PI * 2)],
  ["tour", ANGLE("tour", Math.PI * 2)],
  ["tours", ANGLE("tour", Math.PI * 2)],
];

const UNITS: ReadonlyMap<string, Unit[]> = (() => {
  const table = new Map<string, Unit[]>();
  for (const [key, entry] of UNIT_ENTRIES) {
    table.set(key, [...(table.get(key) ?? []), entry]);
  }
  return table;
})();

const FAMILY_LABELS: Readonly<Record<UnitFamily, string>> = {
  length: "longueur",
  mass: "masse",
  temperature: "température",
  data: "quantité de données",
  rate: "vitesse de transfert",
  speed: "vitesse",
  volume: "contenance",
  area: "surface",
  duration: "durée",
  energy: "énergie",
  pressure: "pression",
  angle: "mesure d'angle",
};

const BIT_SPELLINGS: ReadonlyMap<string, string> = new Map([
  ["Kb", "kbit"],
  ["Mb", "mbit"],
  ["Gb", "gbit"],
  ["Tb", "tbit"],
]);

function unitKey(raw: string): string {
  const trimmed = raw.trim();
  const bits = BIT_SPELLINGS.get(trimmed);
  if (bits !== undefined) {
    return bits;
  }
  if (trimmed === "°") {
    return "°";
  }
  return trimmed
    .toLowerCase()
    .replace(/œ/g, "oe")
    .replace(/²/g, "2")
    .replace(/³/g, "3")
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/^°(?=[cfk]$)/, "")
    .replace(/^deg(?=[cfk]$)/, "");
}

function toKelvin(value: number, label: string): number {
  if (label === "°C") {
    return value + 273.15;
  }
  if (label === "°F") {
    return (value - 32) * (5 / 9) + 273.15;
  }
  return value;
}

function fromKelvin(value: number, label: string): number {
  if (label === "°C") {
    return value - 273.15;
  }
  if (label === "°F") {
    return (value - 273.15) * (9 / 5) + 32;
  }
  return value;
}

export function readAmount(raw: string): number | null {
  const text = raw.trim().replace(/\s/g, "");
  if (!/^[+-]?(\d+([.,]\d*)?|[.,]\d+)(e[+-]?\d+)?$/i.test(text)) {
    return null;
  }
  const value = Number(text.replace(",", "."));
  return Number.isFinite(value) ? value : null;
}

export function convertUnits(rawValue: string, rawFrom: string, rawTo: string): Conversion {
  const value = readAmount(rawValue);
  if (value === null) {
    return { ok: false, error: "Valeur illisible : /convert 12 km mi, /convert 20 c f ou /convert 3 go mio." };
  }
  const fromKey = unitKey(rawFrom);
  const toKey = unitKey(rawTo);
  const fromChoices = UNITS.get(fromKey);
  const toChoices = UNITS.get(toKey);
  if (fromChoices === undefined || toChoices === undefined) {
    return { ok: false, error: `Unité inconnue : ${fromChoices === undefined ? rawFrom : rawTo}.` };
  }
  const pairs = fromChoices.flatMap((from) => toChoices.filter((to) => to.family === from.family).map((to) => ({ from, to })));
  if (pairs.length === 0) {
    return { ok: false, error: `Impossible de convertir une ${FAMILY_LABELS[fromChoices[0].family]} en ${FAMILY_LABELS[toChoices[0].family]}.` };
  }
  if (pairs.length > 1 && fromKey !== toKey) {
    return { ok: false, error: `Unités ambiguës : ${rawFrom} et ${rawTo} se lisent de plusieurs façons, précisez (par exemple min, km ou mois).` };
  }
  const { from, to } = pairs[0];
  if (from.family === "temperature" && toKelvin(value, from.label) < 0) {
    return { ok: false, error: "Température sous le zéro absolu." };
  }
  const result = from.family === "temperature"
    ? fromKelvin(toKelvin(value, from.label), to.label)
    : (value * from.factor) / to.factor;
  if (!Number.isFinite(result)) {
    return { ok: false, error: "Résultat hors limites." };
  }
  return { ok: true, kind: "unit", family: from.family, value, result, from: from.label, to: to.label };
}

export const FIXED_PER_EUR: Readonly<Record<string, number>> = {
  EUR: 1,
  ATS: 13.7603,
  BEF: 40.3399,
  BGN: 1.95583,
  CYP: 0.585274,
  DEM: 1.95583,
  EEK: 15.6466,
  ESP: 166.386,
  FIM: 5.94573,
  FRF: 6.55957,
  GRD: 340.75,
  HRK: 7.5345,
  IEP: 0.787564,
  ITL: 1936.27,
  LTL: 3.4528,
  LUF: 40.3399,
  LVL: 0.702804,
  MTL: 0.4293,
  NLG: 2.20371,
  PTE: 200.482,
  SIT: 239.64,
  SKK: 30.126,
  XOF: 655.957,
  XAF: 655.957,
  XPF: 119.331742,
  KMF: 491.96775,
  STN: 24.5,
};

export const PEGGED_TO_EURO: ReadonlySet<string> = new Set(["XOF", "XAF", "XPF", "KMF", "STN"]);

export const CURRENCY_CODES: ReadonlySet<string> = new Set([
  ...Object.keys(FIXED_PER_EUR),
  "USD", "GBP", "CHF", "JPY", "CAD", "AUD", "NZD", "CNY", "HKD", "SGD", "SEK", "NOK", "DKK", "PLN", "CZK", "HUF", "RON", "TRY",
  "RUB", "UAH", "INR", "KRW", "BRL", "MXN", "ARS", "CLP", "COP", "ZAR", "MAD", "DZD", "TND", "EGP", "NGN", "KES", "AED", "SAR",
  "QAR", "ILS", "THB", "VND", "IDR", "MYR", "PHP", "TWD", "ISK", "RSD", "MDL", "GEL", "AMD", "XCD", "HTG", "MGA", "MUR", "SCR",
  "CDF", "GNF", "BTC", "BAM", "CVE",
]);

export function currencyCode(raw: string): string | null {
  const code = raw.trim().toUpperCase().replace(/€/, "EUR").replace(/^\$$/, "USD").replace(/^£$/, "GBP");
  return /^[A-Z]{3}$/.test(code) && CURRENCY_CODES.has(code) ? code : null;
}

export function rateKey(from: string, to: string): string {
  return `${from}>${to}`;
}

type RateEdge = { to: string; rate: number; at: number | null };

function rateEdges(rates: UserRates): Map<string, RateEdge[]> {
  const edges = new Map<string, RateEdge[]>();
  const link = (from: string, to: string, rate: number, at: number | null): void => {
    if (rate > 0 && Number.isFinite(rate)) {
      edges.set(from, [...(edges.get(from) ?? []), { to, rate, at }]);
    }
  };
  for (const [code, perEuro] of Object.entries(FIXED_PER_EUR)) {
    if (code !== "EUR") {
      link("EUR", code, perEuro, null);
      link(code, "EUR", 1 / perEuro, null);
    }
  }
  for (const [key, entry] of Object.entries(rates)) {
    const [left, right] = key.split(">");
    if (left !== undefined && right !== undefined && left !== right) {
      link(left, right, entry.rate, entry.at);
      link(right, left, 1 / entry.rate, entry.at);
    }
  }
  return edges;
}

function rateBetween(from: string, to: string, rates: UserRates): { rate: number; fixed: boolean; at: number | null } | null {
  if (from === to) {
    return { rate: 1, fixed: true, at: null };
  }
  const edges = rateEdges(rates);
  const seen = new Set<string>([from]);
  let frontier: { code: string; rate: number; fixed: boolean; at: number | null }[] = [{ code: from, rate: 1, fixed: true, at: null }];
  for (let depth = 0; depth < 6 && frontier.length > 0; depth += 1) {
    const next: typeof frontier = [];
    for (const node of frontier) {
      for (const edge of edges.get(node.code) ?? []) {
        if (seen.has(edge.to)) {
          continue;
        }
        const reached = {
          code: edge.to,
          rate: node.rate * edge.rate,
          fixed: node.fixed && edge.at === null,
          at: edge.at === null ? node.at : node.at === null ? edge.at : Math.min(node.at, edge.at),
        };
        if (edge.to === to) {
          return { rate: reached.rate, fixed: reached.fixed, at: reached.at };
        }
        seen.add(edge.to);
        next.push(reached);
      }
    }
    frontier = next;
  }
  return null;
}

export function convertMoney(rawValue: string, rawFrom: string, rawTo: string, rates: UserRates): MoneyConversion {
  const value = readAmount(rawValue);
  const from = currencyCode(rawFrom);
  const to = currencyCode(rawTo);
  if (value === null || from === null || to === null) {
    return { ok: false, error: "Usage : /convert 100 EUR XOF, avec des codes de devise sur trois lettres." };
  }
  const found = rateBetween(from, to, rates);
  if (found === null) {
    return { ok: false, error: `Aucun taux hors ligne de ${from} vers ${to} : seules les parités fixes sont intégrées. Enregistrez le vôtre avec /rate ${from} ${to} <taux>.` };
  }
  const result = value * found.rate;
  if (!Number.isFinite(result)) {
    return { ok: false, error: "Résultat hors limites." };
  }
  return { ok: true, value, result, from, to, rate: found.rate, fixed: found.fixed, peg: PEGGED_TO_EURO.has(from) || PEGGED_TO_EURO.has(to), ratedAt: found.at };
}

export function parseRate(args: string): { ok: true; from: string; to: string; rate: number | null } | { ok: false; error: string } {
  const words = args.trim().split(/\s+/).filter((word) => word !== "");
  const from = currencyCode(words[0] ?? "");
  const to = currencyCode(words[1] ?? "");
  if (from === null || to === null || from === to || words.length > 3) {
    return { ok: false, error: "Usage : /rate EUR USD 1,08 (codes sur trois lettres), /rate list ou /rate clear." };
  }
  if (words.length === 2) {
    return { ok: true, from, to, rate: null };
  }
  const rate = readAmount(words[2]);
  if (rate === null || rate <= 0 || rate > 1e9) {
    return { ok: false, error: "Le taux est un nombre positif, par exemple 1,08." };
  }
  if (FIXED_PER_EUR[from] !== undefined && FIXED_PER_EUR[to] !== undefined) {
    return { ok: false, error: `${from} et ${to} ont une parité fixe officielle : inutile d'enregistrer un taux.` };
  }
  return { ok: true, from, to, rate };
}

const ZONE_ALIASES: ReadonlyMap<string, string> = new Map([
  ["paris", "Europe/Paris"],
  ["france", "Europe/Paris"],
  ["lyon", "Europe/Paris"],
  ["marseille", "Europe/Paris"],
  ["bruxelles", "Europe/Brussels"],
  ["brussels", "Europe/Brussels"],
  ["geneve", "Europe/Zurich"],
  ["zurich", "Europe/Zurich"],
  ["londres", "Europe/London"],
  ["london", "Europe/London"],
  ["dublin", "Europe/Dublin"],
  ["lisbonne", "Europe/Lisbon"],
  ["lisbon", "Europe/Lisbon"],
  ["madrid", "Europe/Madrid"],
  ["barcelone", "Europe/Madrid"],
  ["rome", "Europe/Rome"],
  ["berlin", "Europe/Berlin"],
  ["amsterdam", "Europe/Amsterdam"],
  ["vienne", "Europe/Vienna"],
  ["varsovie", "Europe/Warsaw"],
  ["prague", "Europe/Prague"],
  ["athenes", "Europe/Athens"],
  ["helsinki", "Europe/Helsinki"],
  ["stockholm", "Europe/Stockholm"],
  ["oslo", "Europe/Oslo"],
  ["kiev", "Europe/Kyiv"],
  ["kyiv", "Europe/Kyiv"],
  ["istanbul", "Europe/Istanbul"],
  ["moscou", "Europe/Moscow"],
  ["moscow", "Europe/Moscow"],
  ["newyork", "America/New_York"],
  ["nyc", "America/New_York"],
  ["ny", "America/New_York"],
  ["washington", "America/New_York"],
  ["boston", "America/New_York"],
  ["miami", "America/New_York"],
  ["toronto", "America/Toronto"],
  ["montreal", "America/Toronto"],
  ["quebec", "America/Toronto"],
  ["chicago", "America/Chicago"],
  ["denver", "America/Denver"],
  ["losangeles", "America/Los_Angeles"],
  ["la", "America/Los_Angeles"],
  ["sanfrancisco", "America/Los_Angeles"],
  ["seattle", "America/Los_Angeles"],
  ["vancouver", "America/Vancouver"],
  ["mexico", "America/Mexico_City"],
  ["saopaulo", "America/Sao_Paulo"],
  ["rio", "America/Sao_Paulo"],
  ["buenosaires", "America/Argentina/Buenos_Aires"],
  ["martinique", "America/Martinique"],
  ["guadeloupe", "America/Guadeloupe"],
  ["cayenne", "America/Cayenne"],
  ["guyane", "America/Cayenne"],
  ["honolulu", "Pacific/Honolulu"],
  ["tahiti", "Pacific/Tahiti"],
  ["noumea", "Pacific/Noumea"],
  ["auckland", "Pacific/Auckland"],
  ["sydney", "Australia/Sydney"],
  ["melbourne", "Australia/Melbourne"],
  ["perth", "Australia/Perth"],
  ["tokyo", "Asia/Tokyo"],
  ["seoul", "Asia/Seoul"],
  ["pekin", "Asia/Shanghai"],
  ["beijing", "Asia/Shanghai"],
  ["shanghai", "Asia/Shanghai"],
  ["hongkong", "Asia/Hong_Kong"],
  ["taipei", "Asia/Taipei"],
  ["singapour", "Asia/Singapore"],
  ["singapore", "Asia/Singapore"],
  ["bangkok", "Asia/Bangkok"],
  ["hanoi", "Asia/Bangkok"],
  ["jakarta", "Asia/Jakarta"],
  ["manille", "Asia/Manila"],
  ["mumbai", "Asia/Kolkata"],
  ["bombay", "Asia/Kolkata"],
  ["delhi", "Asia/Kolkata"],
  ["inde", "Asia/Kolkata"],
  ["dubai", "Asia/Dubai"],
  ["doha", "Asia/Qatar"],
  ["riyad", "Asia/Riyadh"],
  ["telaviv", "Asia/Jerusalem"],
  ["jerusalem", "Asia/Jerusalem"],
  ["beyrouth", "Asia/Beirut"],
  ["lecaire", "Africa/Cairo"],
  ["caire", "Africa/Cairo"],
  ["casablanca", "Africa/Casablanca"],
  ["rabat", "Africa/Casablanca"],
  ["alger", "Africa/Algiers"],
  ["tunis", "Africa/Tunis"],
  ["dakar", "Africa/Dakar"],
  ["abidjan", "Africa/Abidjan"],
  ["kinshasa", "Africa/Kinshasa"],
  ["lagos", "Africa/Lagos"],
  ["nairobi", "Africa/Nairobi"],
  ["johannesburg", "Africa/Johannesburg"],
  ["reunion", "Indian/Reunion"],
  ["lareunion", "Indian/Reunion"],
  ["mayotte", "Indian/Mayotte"],
  ["maurice", "Indian/Mauritius"],
]);

const ZONE_ABBREVIATIONS: ReadonlyMap<string, string> = new Map([
  ["cet", "Europe/Paris"],
  ["cest", "Europe/Paris"],
  ["wet", "Europe/Lisbon"],
  ["bst", "Europe/London"],
  ["eet", "Europe/Athens"],
  ["est", "America/New_York"],
  ["edt", "America/New_York"],
  ["cst", "America/Chicago"],
  ["cdt", "America/Chicago"],
  ["mst", "America/Denver"],
  ["mdt", "America/Denver"],
  ["pst", "America/Los_Angeles"],
  ["pdt", "America/Los_Angeles"],
  ["jst", "Asia/Tokyo"],
  ["kst", "Asia/Seoul"],
  ["ist", "Asia/Kolkata"],
  ["aest", "Australia/Sydney"],
  ["aedt", "Australia/Sydney"],
]);

export function zoneLookup(raw: string, localZone: string): { zone: string; note: string | null } | null {
  const key = raw.trim();
  const lowered = key.toLowerCase();
  if (lowered === "local" || lowered === "ici") {
    return { zone: localZone, note: null };
  }
  const folded = lowered.normalize("NFD").replace(/\p{M}/gu, "").replace(/[\s_.'’-]/g, "");
  const alias = ZONE_ALIASES.get(folded);
  if (alias !== undefined) {
    return { zone: alias, note: null };
  }
  const abbreviation = ZONE_ABBREVIATIONS.get(folded);
  if (abbreviation !== undefined) {
    return { zone: abbreviation, note: `${key.toUpperCase()} lu comme ${abbreviation}, heure d'été comprise` };
  }
  const candidate = lowered === "utc" || lowered === "gmt" || lowered === "z" ? "UTC" : key;
  try {
    return { zone: new Intl.DateTimeFormat("en-US", { timeZone: candidate }).resolvedOptions().timeZone, note: null };
  } catch {
    return null;
  }
}

export function zoneName(raw: string, localZone: string): string | null {
  return zoneLookup(raw, localZone)?.zone ?? null;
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
  const asUtc = Date.UTC(read("year"), read("month") - 1, read("day"), read("hour") % 24, read("minute"), read("second"));
  return asUtc - Math.floor(instant / 1000) * 1000;
}

function wallParts(instant: number, zone: string): { year: number; month: number; day: number; weekday: number; hour: number; minute: number } {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone: zone,
    hourCycle: "h23",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    weekday: "short",
    hour: "2-digit",
    minute: "2-digit",
  }).formatToParts(new Date(instant));
  const read = (type: Intl.DateTimeFormatPartTypes): number => Number(parts.find((part) => part.type === type)?.value ?? 0);
  const weekday = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].indexOf(parts.find((part) => part.type === "weekday")?.value ?? "");
  return { year: read("year"), month: read("month"), day: read("day"), weekday, hour: read("hour") % 24, minute: read("minute") };
}

function daysIn(year: number, month: number): number {
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

export function wallTimeToUnix(year: number, month: number, day: number, hour: number, minute: number, zone: string): number | null {
  if (month < 1 || month > 12 || day < 1 || day > daysIn(year, month) || hour > 23 || minute > 59 || hour < 0 || minute < 0) {
    return null;
  }
  const guess = Date.UTC(year, month - 1, day, hour, minute);
  let instant = guess - zoneOffsetMs(guess, zone);
  instant = guess - zoneOffsetMs(instant, zone);
  return Number.isFinite(instant) ? Math.floor(instant / 1000) : null;
}

export function wallClockToUnix(wall: string, zone: string, now: number): number | null {
  const full = /^(\d{4})-(\d{2})-(\d{2})[T@ ](\d{1,2})[:h](\d{2})$/i.exec(wall.trim());
  const short = /^(\d{1,2})[:h](\d{2})$/i.exec(wall.trim());
  if (full !== null) {
    const [year, month, day, hour, minute] = full.slice(1).map(Number);
    return wallTimeToUnix(year, month, day, hour, minute, zone);
  }
  if (short !== null) {
    const { year, month, day } = wallParts(now, zone);
    const [hour, minute] = short.slice(1).map(Number);
    return wallTimeToUnix(year, month, day, hour, minute, zone);
  }
  return null;
}

export function convertZone(wall: string, rawFrom: string, rawTo: string, now: number, locale: string, localZone: string): ZoneConversion {
  const fromZone = zoneName(rawFrom, localZone);
  const toZone = zoneName(rawTo, localZone);
  if (fromZone === null || toZone === null) {
    return { ok: false, error: `Fuseau inconnu : ${fromZone === null ? rawFrom : rawTo}. Exemples : Paris, Tokyo, America/New_York, UTC, local.` };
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

export function offsetLabel(instant: number, zone: string): string {
  const minutes = Math.round(zoneOffsetMs(instant, zone) / 60_000);
  if (minutes === 0) {
    return "UTC";
  }
  const sign = minutes > 0 ? "+" : "−";
  const hours = Math.floor(Math.abs(minutes) / 60);
  const rest = Math.abs(minutes) % 60;
  return `UTC${sign}${hours}${rest === 0 ? "" : `:${String(rest).padStart(2, "0")}`}`;
}

export function worldClock(names: readonly string[], now: number, locale: string, localZone: string): { lines: ClockLine[]; unknown: string[] } {
  const lines: ClockLine[] = [];
  const unknown: string[] = [];
  for (const name of names) {
    const found = zoneLookup(name, localZone);
    if (found === null) {
      unknown.push(name);
      continue;
    }
    if (lines.some((line) => line.zone === found.zone)) {
      continue;
    }
    const at = new Date(now);
    lines.push({
      zone: found.zone,
      time: new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", timeZone: found.zone }).format(at),
      date: new Intl.DateTimeFormat(locale, { weekday: "long", day: "numeric", month: "long", timeZone: found.zone }).format(at),
      offset: offsetLabel(now, found.zone),
      note: found.note,
    });
  }
  return { lines, unknown };
}

const WHEN_UNITS: ReadonlyArray<readonly [RegExp, number]> = [
  [/^(s|sec|secs|seconde|secondes)$/, 1],
  [/^(m|min|mins|minute|minutes)$/, 60],
  [/^(h|heure|heures)$/, 3_600],
  [/^(j|d|jour|jours)$/, 86_400],
  [/^(sem|semaine|semaines|w)$/, 604_800],
];

function unitSeconds(word: string): number | null {
  return WHEN_UNITS.find(([pattern]) => pattern.test(word))?.[1] ?? null;
}

function compactDuration(word: string): number | null {
  const clock = /^(\d{1,3})h(\d{1,2})$/.exec(word);
  if (clock !== null) {
    return Number(clock[1]) * 3_600 + Number(clock[2]) * 60;
  }
  let total = 0;
  let rest = word;
  while (rest !== "") {
    const part = /^(\d{1,6})([a-z]+)/.exec(rest);
    if (part === null) {
      return null;
    }
    const size = unitSeconds(part[2]);
    if (size === null) {
      return null;
    }
    total += Number(part[1]) * size;
    rest = rest.slice(part[0].length);
  }
  return total > 0 ? total : null;
}

function relativeSeconds(words: readonly string[], index: number): { secs: number; used: number } | null {
  const first = words[index] ?? "";
  const second = words[index + 1] ?? "";
  const amount = first === "une" || first === "un" ? "1" : first;
  if (/^\d{1,6}$/.test(amount)) {
    const size = unitSeconds(second);
    return size === null ? null : { secs: Number(amount) * size, used: 2 };
  }
  const compact = compactDuration(first);
  return compact === null ? null : { secs: compact, used: 1 };
}

const WEEKDAY_WORDS = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];

const PERIOD_TIMES: ReadonlyMap<string, readonly [number, number]> = new Map([
  ["matin", [9, 0]],
  ["midi", [12, 0]],
  ["apres-midi", [14, 0]],
  ["apresmidi", [14, 0]],
  ["aprem", [14, 0]],
  ["soir", [19, 0]],
  ["soiree", [20, 0]],
  ["minuit", [0, 0]],
]);

function fold(word: string): string {
  return word.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "").replace(/[’']/g, "'");
}

function clockWord(word: string): readonly [number, number] | null {
  const period = PERIOD_TIMES.get(word);
  if (period !== undefined) {
    return period;
  }
  const found = /^(\d{1,2})(?:h(\d{2})?|:(\d{2}))$/.exec(word);
  if (found === null) {
    return null;
  }
  const hour = Number(found[1]);
  const minute = Number(found[2] ?? found[3] ?? "0");
  return hour > 23 || minute > 59 ? null : [hour, minute];
}

function shiftDate(year: number, month: number, day: number, days: number): { year: number; month: number; day: number } {
  const moved = new Date(Date.UTC(year, month - 1, day + days));
  return { year: moved.getUTCFullYear(), month: moved.getUTCMonth() + 1, day: moved.getUTCDate() };
}

function bounded(at: number, nowSecs: number, used: number): WhenResult {
  const delta = at - nowSecs;
  if (delta < WHEN_MIN_SECS) {
    return { ok: false, error: "Ce moment est déjà passé ou trop proche : un rappel se programme au moins une minute à l'avance." };
  }
  if (delta > WHEN_MAX_SECS) {
    return { ok: false, error: "Un rappel se programme au plus 365 jours à l'avance." };
  }
  return { ok: true, at, used };
}

export function parseWhen(input: string, now: number, zone: string): WhenResult {
  const words = input.trim().split(/\s+/).filter((word) => word !== "").map(fold);
  const nowSecs = Math.floor(now / 1000);
  const usage = "Moment illisible : dans 20m, demain 9h, lundi 14h30, le 12/12 18h ou 2026-12-01 09:00.";
  if (words.length === 0) {
    return { ok: false, error: usage };
  }
  const later = words[0] === "dans";
  let index = later ? 1 : 0;
  const clockFirst = !later && /^\d{1,2}(h\d{2}|:\d{2})$/.test(words[index] ?? "");
  const relative = clockFirst ? null : relativeSeconds(words, index);
  if (relative !== null) {
    return bounded(nowSecs + relative.secs, nowSecs, index + relative.used);
  }
  if (later) {
    return { ok: false, error: usage };
  }
  const today = wallParts(now, zone);
  let date: { year: number; month: number; day: number } | null = null;
  let weekday = false;
  let explicit = false;
  let period: readonly [number, number] | null = null;
  if (words[index] === "le") {
    index += 1;
  }
  const word = words[index] ?? "";
  const dayOffsets: Readonly<Record<string, number>> = { "aujourd'hui": 0, aujourdhui: 0, demain: 1, "apres-demain": 2, apresdemain: 2 };
  const iso = /^(\d{4})-(\d{2})-(\d{2})$/.exec(word);
  const slashed = /^(\d{1,2})\/(\d{1,2})(?:\/(\d{2}|\d{4}))?$/.exec(word);
  if (dayOffsets[word] !== undefined) {
    date = shiftDate(today.year, today.month, today.day, dayOffsets[word]);
    index += 1;
  } else if (WEEKDAY_WORDS.includes(word)) {
    const target = WEEKDAY_WORDS.indexOf(word);
    const ahead = (target - today.weekday + 7) % 7;
    index += 1;
    const next = words[index] === "prochain" || words[index] === "prochaine";
    if (next) {
      index += 1;
    }
    date = shiftDate(today.year, today.month, today.day, next && ahead === 0 ? 7 : ahead);
    weekday = !next;
  } else if (iso !== null) {
    date = { year: Number(iso[1]), month: Number(iso[2]), day: Number(iso[3]) };
    explicit = true;
    index += 1;
  } else if (slashed !== null) {
    const year = slashed[3] === undefined ? today.year : slashed[3].length === 2 ? 2000 + Number(slashed[3]) : Number(slashed[3]);
    date = { year, month: Number(slashed[2]), day: Number(slashed[1]) };
    explicit = slashed[3] !== undefined;
    index += 1;
    if (!explicit) {
      const probe = wallTimeToUnix(date.year, date.month, date.day, 23, 59, zone);
      if (probe !== null && probe <= nowSecs) {
        date = { ...date, year: date.year + 1 };
      }
    }
  } else if ((word === "ce" || word === "cet" || word === "cette") && PERIOD_TIMES.has(words[index + 1] ?? "")) {
    period = PERIOD_TIMES.get(words[index + 1] ?? "") ?? null;
    date = { year: today.year, month: today.month, day: today.day };
    index += 2;
  }
  if (words[index] === "a" || words[index] === "à" || words[index] === "vers" || words[index] === "at") {
    index += 1;
  }
  const clock = period ?? clockWord(words[index] ?? "");
  if (period === null && clock !== null) {
    index += 1;
  }
  if (date === null && clock === null) {
    return { ok: false, error: usage };
  }
  const [hour, minute] = clock ?? [9, 0];
  let day = date ?? { year: today.year, month: today.month, day: today.day };
  let at = wallTimeToUnix(day.year, day.month, day.day, hour, minute, zone);
  if (at === null) {
    return { ok: false, error: "Cette date n'existe pas." };
  }
  if (at <= nowSecs && !explicit) {
    if (date === null) {
      day = shiftDate(day.year, day.month, day.day, 1);
    } else if (weekday) {
      day = shiftDate(day.year, day.month, day.day, 7);
    } else {
      return { ok: false, error: "Ce moment est déjà passé." };
    }
    at = wallTimeToUnix(day.year, day.month, day.day, hour, minute, zone);
    if (at === null) {
      return { ok: false, error: "Cette date n'existe pas." };
    }
  }
  return bounded(at, nowSecs, index);
}

export function whenLabel(at: number, now: number, locale: string, zone: string): string {
  const sameYear = wallParts(at * 1000, zone).year === wallParts(now, zone).year;
  return new Intl.DateTimeFormat(locale, {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: sameYear ? undefined : "numeric",
    hour: "2-digit",
    minute: "2-digit",
    timeZone: zone,
  }).format(new Date(at * 1000));
}
