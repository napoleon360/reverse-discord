import { READABLE_CONTRAST, contrast, mix } from "./accent";
import type { Rgb } from "./accent";
import { cssColor } from "./cosmeticIds";

export type NamePlace = "message" | "mention" | "list" | "card";
export type NameInk = (color: string | null, place: NamePlace, painted?: boolean) => string | null;
export type Shade = readonly [red: number, green: number, blue: number, alpha: number];
type Layers = readonly (readonly string[])[];

const STEPS = 40;
const REMEMBERED = 600;
const BLACK: Rgb = [0, 0, 0];
const WHITE: Rgb = [255, 255, 255];
const DARK: Rgb = [29, 33, 42];
const SHEEN: readonly Rgb[] = [
  [120, 220, 255],
  [255, 150, 230],
];
const SHEEN_SHARE = 0.45;
const RAMP_SAMPLES = 8;

const MESSAGES: Layers = [
  ["surface-main"],
  ["bg-message-hover"],
  ["surface-main", "bg-accent-tint"],
  ["surface-main", "bg-warning-tint"],
  ["bg-message-hover", "bg-accent-tint"],
];

export const NAME_LAYERS: Readonly<Record<NamePlace, Layers>> = {
  message: MESSAGES,
  mention: [...MESSAGES, ["surface-raised"], ["surface-inset"]].flatMap((layers) =>
    ["bg-mention", "bg-mention-hover", "bg-mention-self"].map((mark) => [...layers, mark]),
  ),
  list: [["surface-sidebar"], ["surface-raised"]],
  card: [["surface-raised"], ["bg-floating"], ["bg-selected"]],
};

export const NAME_TOKENS = [...new Set(Object.values(NAME_LAYERS).flat(2))];

function clamped(value: number, highest: number): number {
  return Math.min(Math.max(value, 0), highest);
}

function numeric(raw: string, whole: number): number {
  return raw.endsWith("%") ? (Number.parseFloat(raw) / 100) * whole : Number.parseFloat(raw);
}

export function shadeOf(raw: string): Shade | null {
  const text = raw.trim();
  const hex = /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(text)?.[1];
  if (hex !== undefined) {
    const full = hex.length < 6 ? [...hex].map((digit) => digit + digit).join("") : hex;
    const at = (index: number): number => Number.parseInt(full.slice(index * 2, index * 2 + 2), 16);
    return [at(0), at(1), at(2), full.length === 8 ? at(3) / 255 : 1];
  }
  const parts = /^rgba?\(([^()]+)\)$/i.exec(text)?.[1].split(/[\s,/]+/).filter((part) => part !== "");
  if (parts === undefined || parts.length < 3 || parts.some((part) => !/^[-+]?[\d.]+%?$/.test(part))) {
    return null;
  }
  const [red, green, blue] = parts.slice(0, 3).map((part) => Math.round(clamped(numeric(part, 255), 255)));
  return [red, green, blue, parts[3] === undefined ? 1 : clamped(numeric(parts[3], 1), 1)];
}

function over(shade: Shade, below: Rgb): Rgb {
  return mix(below, [shade[0], shade[1], shade[2]], shade[3]);
}

export function lowestContrast(color: Rgb, grounds: readonly Rgb[]): number {
  return Math.min(...grounds.map((ground) => contrast(color, ground)));
}

export function readableInk(color: Rgb, grounds: readonly Rgb[]): Rgb {
  let best = color;
  let reached = lowestContrast(color, grounds);
  for (let step = 1; step <= STEPS && reached < READABLE_CONTRAST; step += 1) {
    for (const end of [WHITE, BLACK]) {
      const candidate = mix(color, end, step / STEPS);
      const found = lowestContrast(candidate, grounds);
      if (found > reached) {
        best = candidate;
        reached = found;
      }
    }
  }
  return best;
}

function rampContrast(stops: readonly Rgb[], grounds: readonly Rgb[]): number {
  let lowest = Number.POSITIVE_INFINITY;
  for (let index = 1; index < stops.length; index += 1) {
    for (let sample = 0; sample <= RAMP_SAMPLES; sample += 1) {
      lowest = Math.min(lowest, lowestContrast(mix(stops[index - 1], stops[index], sample / RAMP_SAMPLES), grounds));
    }
  }
  return lowest;
}

export function readableRamp(stops: readonly Rgb[], grounds: readonly Rgb[]): readonly Rgb[] {
  let best = stops;
  let reached = rampContrast(stops, grounds);
  for (let step = 1; step <= STEPS && reached < READABLE_CONTRAST; step += 1) {
    for (const end of [WHITE, BLACK]) {
      const candidate = stops.map((stop) => mix(stop, end, step / STEPS));
      const found = rampContrast(candidate, grounds);
      if (found > reached) {
        best = candidate;
        reached = found;
      }
    }
  }
  return best;
}

export function paintStops(paint: string): readonly Rgb[] {
  const [first, second] = paint.split(" ");
  const base = shadeOf(first);
  if (base === null || second === undefined) {
    return [];
  }
  const start = over(base, DARK);
  const end = shadeOf(second);
  return end === null
    ? [start, ...SHEEN.map((tint) => mix(start, tint, SHEEN_SHARE)), start]
    : [start, over(end, DARK)];
}

function ramp(inks: readonly string[]): string {
  return `linear-gradient(90deg, ${[...inks, ...inks.slice(0, -1).reverse()].join(", ")})`;
}

export function inkFrom(token: (name: string) => Shade | null): NameInk {
  const grounds = new Map<NamePlace, Rgb[]>();
  const known = new Map<string, string>();
  const groundsOf = (place: NamePlace): Rgb[] => {
    const found =
      grounds.get(place) ??
      NAME_LAYERS[place].map((layers) =>
        layers.reduce<Rgb>((below, name) => over(token(name) ?? [0, 0, 0, 0], below), DARK),
      );
    grounds.set(place, found);
    return found;
  };
  return (paint, place, painted = false) => {
    const color = paint?.split(" ")[0] ?? null;
    const shade = color === null ? null : shadeOf(color);
    const stops = paint === null ? [] : paintStops(paint);
    if (painted && stops.length === 0) {
      return null;
    }
    if (paint === null || shade === null) {
      return color;
    }
    const key = `${place}${paint}${painted ? "*" : ""}`;
    const held = known.get(key);
    if (held !== undefined) {
      return held;
    }
    const shades = stops.length === 0 ? [readableInk(over(shade, DARK), groundsOf(place))] : readableRamp(stops, groundsOf(place));
    const inks = shades.map(([red, green, blue]) => cssColor((red << 16) | (green << 8) | blue));
    const ink = painted ? ramp(inks) : inks[0];
    if (known.size >= REMEMBERED) {
      known.clear();
    }
    known.set(key, ink);
    return ink;
  };
}
