export type Rgb = readonly [number, number, number];

export type ThemedPalette = {
  text: string;
  muted: string;
  panel: string;
  pill: string;
  border: string;
  ratio: number;
};

export const AA_BODY = 4.5;
export const AA_LARGE = 3;
export const LIGHT_TEXT: Rgb = [255, 255, 255];
export const DARK_TEXT: Rgb = [17, 18, 20];
const SAMPLES = 17;
const ALPHA_STEP = 0.02;
const PANEL_FLOOR = 0.24;
const MUTED_PULL = 0.24;
const PILL_LIFT = 0.12;

export function rgbOf(color: number): Rgb {
  return [(color >> 16) & 0xff, (color >> 8) & 0xff, color & 0xff];
}

export function parseHex(raw: string): number | null {
  const match = /^#([0-9a-fA-F]{6})$/.exec(raw.trim());
  return match === null ? null : Number.parseInt(match[1] ?? "", 16);
}

export function hexOfRgb(rgb: Rgb): string {
  return `#${rgb.map((part) => Math.round(Math.min(255, Math.max(0, part))).toString(16).padStart(2, "0")).join("")}`;
}

export function hexOfColor(color: number): string {
  return hexOfRgb(rgbOf(color));
}

function channel(value: number): number {
  const scaled = value / 255;
  return scaled <= 0.03928 ? scaled / 12.92 : ((scaled + 0.055) / 1.055) ** 2.4;
}

export function luminance(rgb: Rgb): number {
  return 0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2]);
}

export function ratio(first: Rgb, second: Rgb): number {
  const a = luminance(first);
  const b = luminance(second);
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

export function mix(from: Rgb, to: Rgb, amount: number): Rgb {
  const t = Math.min(1, Math.max(0, amount));
  return [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t, from[2] + (to[2] - from[2]) * t];
}

export function gradientSamples(primary: number, accent: number, count = SAMPLES): Rgb[] {
  const start = rgbOf(primary);
  const end = rgbOf(accent);
  return Array.from({ length: count }, (_, index) => mix(start, end, index / (count - 1)));
}

export function worstRatio(text: Rgb, backgrounds: readonly Rgb[]): number {
  return backgrounds.reduce((worst, background) => Math.min(worst, ratio(text, background)), Number.POSITIVE_INFINITY);
}

function rounded(value: number): number {
  return Math.round(value * 100) / 100;
}

function layered(text: Rgb, veil: Rgb, alpha: number, samples: readonly Rgb[]) {
  const panels = samples.map((sample) => mix(sample, veil, alpha));
  const muted = mix(text, veil, MUTED_PULL);
  const pills = panels.map((panel) => mix(panel, text, PILL_LIFT));
  const body = worstRatio(text, panels);
  return {
    panels,
    muted,
    worst: Math.min(body, worstRatio(muted, panels), worstRatio(text, pills)),
    body,
  };
}

export function themedPalette(primary: number, accent: number, over: readonly Rgb[] = []): ThemedPalette {
  const samples = [...gradientSamples(primary, accent), ...over];
  const light = worstRatio(LIGHT_TEXT, samples);
  const dark = worstRatio(DARK_TEXT, samples);
  const text = light >= dark ? LIGHT_TEXT : DARK_TEXT;
  const veil: Rgb = text === LIGHT_TEXT ? [0, 0, 0] : [255, 255, 255];
  let alpha = PANEL_FLOOR;
  let outcome = layered(text, veil, alpha, samples);
  while (outcome.worst < AA_BODY && alpha < 1) {
    alpha = Math.min(1, alpha + ALPHA_STEP);
    outcome = layered(text, veil, alpha, samples);
  }
  const veilCss = text === LIGHT_TEXT ? "0, 0, 0" : "255, 255, 255";
  const textCss = text === LIGHT_TEXT ? "255, 255, 255" : "17, 18, 20";
  return {
    text: hexOfRgb(text),
    muted: hexOfRgb(outcome.muted),
    panel: `rgba(${veilCss}, ${rounded(alpha)})`,
    pill: `rgba(${textCss}, ${PILL_LIFT})`,
    border: `rgba(${textCss}, 0.24)`,
    ratio: rounded(outcome.body),
  };
}

export function bannerText(primary: number, accent: number): { text: string; ratio: number } {
  const samples = gradientSamples(primary, accent);
  const light = worstRatio(LIGHT_TEXT, samples);
  const dark = worstRatio(DARK_TEXT, samples);
  return light >= dark ? { text: hexOfRgb(LIGHT_TEXT), ratio: rounded(light) } : { text: hexOfRgb(DARK_TEXT), ratio: rounded(dark) };
}

export function plateVeil(text: Rgb, sidebar: Rgb, stops: readonly Rgb[], floor: number): number {
  const target = Math.min(AA_BODY, ratio(text, sidebar));
  let alpha = floor;
  while (alpha < 1 && worstRatio(text, stops.map((stop) => mix(stop, sidebar, alpha))) < target) {
    alpha = Math.min(1, alpha + ALPHA_STEP);
  }
  return rounded(alpha);
}

export function formatRatio(value: number): string {
  return `${value.toFixed(1).replace(".", ",")}:1`;
}
