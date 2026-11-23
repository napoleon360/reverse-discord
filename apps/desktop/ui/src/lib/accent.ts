export type Rgb = readonly [number, number, number];

export const ACCENT_MAX = 0xffffff;
export const READABLE_CONTRAST = 4.5;

export function isAccent(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= ACCENT_MAX;
}

export function rgbOf(value: number): Rgb {
  return [(value >> 16) & 0xff, (value >> 8) & 0xff, value & 0xff];
}

export function hexOf(value: number): string {
  return `#${value.toString(16).padStart(6, "0")}`;
}

export function parseHex(raw: string): number | null {
  const match = /^#?([0-9a-f]{6})$/i.exec(raw.trim());
  return match === null ? null : Number.parseInt(match[1], 16);
}

export function parseColor(raw: string): Rgb | null {
  const hex = parseHex(raw);
  if (hex !== null) {
    return rgbOf(hex);
  }
  const match = /^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)/i.exec(raw.trim());
  if (match === null) {
    return null;
  }
  return [Number(match[1]), Number(match[2]), Number(match[3])];
}

function channel(value: number): number {
  const scaled = value / 255;
  return scaled <= 0.03928 ? scaled / 12.92 : ((scaled + 0.055) / 1.055) ** 2.4;
}

export function luminance(color: Rgb): number {
  return 0.2126 * channel(color[0]) + 0.7152 * channel(color[1]) + 0.0722 * channel(color[2]);
}

export function contrast(left: Rgb, right: Rgb): number {
  const [light, dark] = [luminance(left), luminance(right)].sort((a, b) => b - a);
  return (light + 0.05) / (dark + 0.05);
}

export function mix(color: Rgb, target: Rgb, amount: number): Rgb {
  const share = Math.min(Math.max(amount, 0), 1);
  return [
    Math.round(color[0] + (target[0] - color[0]) * share),
    Math.round(color[1] + (target[1] - color[1]) * share),
    Math.round(color[2] + (target[2] - color[2]) * share),
  ];
}

export function css(color: Rgb, alpha = 1): string {
  return alpha >= 1
    ? `rgb(${color[0]}, ${color[1]}, ${color[2]})`
    : `rgba(${color[0]}, ${color[1]}, ${color[2]}, ${alpha})`;
}

const WHITE: Rgb = [255, 255, 255];
const BLACK: Rgb = [0, 0, 0];
const INK: Rgb = [17, 19, 24];

export function readableOn(color: Rgb, background: Rgb): Rgb {
  const toward = luminance(background) < 0.18 ? WHITE : BLACK;
  for (let step = 0; step <= 20; step += 1) {
    const candidate = mix(color, toward, step / 20);
    if (contrast(candidate, background) >= READABLE_CONTRAST) {
      return candidate;
    }
  }
  return toward;
}

export function textOn(color: Rgb): Rgb {
  return contrast(WHITE, color) >= contrast(INK, color) ? WHITE : INK;
}

export function solidFill(color: Rgb): Rgb {
  if (contrast(WHITE, color) >= READABLE_CONTRAST || contrast(INK, color) >= READABLE_CONTRAST) {
    return color;
  }
  for (let step = 1; step <= 20; step += 1) {
    const candidate = mix(color, BLACK, step / 20);
    if (contrast(WHITE, candidate) >= READABLE_CONTRAST) {
      return candidate;
    }
  }
  return BLACK;
}

export function accentTokens(value: number, surface: Rgb): Record<string, string> {
  const base = rgbOf(value);
  const fill = solidFill(base);
  const fillEnd = mix(fill, BLACK, 0.18);
  const brandEnd = mix(base, WHITE, 0.25);
  const readable = readableOn(base, surface);
  const mention = readableOn(mix(base, WHITE, 0.45), surface);
  return {
    "--rcord-brand": css(base),
    "--rcord-brand-end": css(brandEnd),
    "--rcord-brand-gradient": `linear-gradient(135deg, ${css(base)} 0%, ${css(brandEnd)} 100%)`,
    "--rcord-accent": css(fill),
    "--rcord-accent-end": css(fillEnd),
    "--rcord-accent-gradient": `linear-gradient(135deg, ${css(fill)} 0%, ${css(fillEnd)} 100%)`,
    "--rcord-text-on-accent": css(textOn(fill)),
    "--rcord-text-accent": css(readable),
    "--rcord-text-link": css(readable),
    "--rcord-text-mention": css(mention),
    "--rcord-glow-brand": css(base, 0.42),
    "--rcord-focus-ring": css(readable),
    "--rcord-bg-accent-faint": css(base, 0.12),
    "--rcord-bg-accent-tint": css(base, 0.14),
    "--rcord-bg-accent-soft": css(base, 0.22),
    "--rcord-bg-mention": css(base, 0.3),
    "--rcord-bg-mention-hover": css(base, 0.5),
  };
}

export const ACCENT_PROPERTIES: readonly string[] = Object.keys(accentTokens(0x6366f1, [29, 33, 42]));
