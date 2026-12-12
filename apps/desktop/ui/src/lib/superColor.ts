const STORE_KEY = "rcord.superColors";
const KEPT = 200;
const SIDE = 24;

const known = new Map<string, string>();
const pending = new Map<string, Promise<string>>();
let restored = false;

function restore(): void {
  if (restored) {
    return;
  }
  restored = true;
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(STORE_KEY) ?? "{}");
    if (raw !== null && typeof raw === "object") {
      for (const [emoji, color] of Object.entries(raw as Record<string, unknown>)) {
        if (typeof color === "string" && /^#[0-9a-f]{6}$/.test(color)) {
          known.set(emoji, color);
        }
      }
    }
  } catch {
    known.clear();
  }
}

function persist(): void {
  try {
    const kept = [...known.entries()].slice(-KEPT);
    localStorage.setItem(STORE_KEY, JSON.stringify(Object.fromEntries(kept)));
  } catch {
    return;
  }
}

function hex(value: number): string {
  return Math.max(0, Math.min(255, Math.round(value))).toString(16).padStart(2, "0");
}

function fromHsl(hue: number, saturation: number, lightness: number): string {
  const chroma = (1 - Math.abs(2 * lightness - 1)) * saturation;
  const part = chroma * (1 - Math.abs(((hue / 60) % 2) - 1));
  const base = lightness - chroma / 2;
  const [red, green, blue] =
    hue < 60
      ? [chroma, part, 0]
      : hue < 120
        ? [part, chroma, 0]
        : hue < 180
          ? [0, chroma, part]
          : hue < 240
            ? [0, part, chroma]
            : hue < 300
              ? [part, 0, chroma]
              : [chroma, 0, part];
  return `#${hex((red + base) * 255)}${hex((green + base) * 255)}${hex((blue + base) * 255)}`;
}

export function fallbackColor(emoji: string): string {
  let hash = 0;
  for (const point of emoji) {
    hash = (hash * 31 + (point.codePointAt(0) ?? 0)) >>> 0;
  }
  return fromHsl(hash % 360, 0.7, 0.55);
}

export function dominantColor(pixels: ArrayLike<number>): string | null {
  let red = 0;
  let green = 0;
  let blue = 0;
  let weight = 0;
  for (let index = 0; index + 3 < pixels.length; index += 4) {
    const alpha = pixels[index + 3] / 255;
    const r = pixels[index];
    const g = pixels[index + 1];
    const b = pixels[index + 2];
    const spread = (Math.max(r, g, b) - Math.min(r, g, b)) / 255;
    const share = alpha * (0.15 + spread);
    red += r * share;
    green += g * share;
    blue += b * share;
    weight += share;
  }
  if (weight < 1) {
    return null;
  }
  return `#${hex(red / weight)}${hex(green / weight)}${hex(blue / weight)}`;
}

function sampleCanvas(paint: (context: CanvasRenderingContext2D) => void): string | null {
  const canvas = document.createElement("canvas");
  canvas.width = SIDE;
  canvas.height = SIDE;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (context === null) {
    return null;
  }
  paint(context);
  try {
    return dominantColor(context.getImageData(0, 0, SIDE, SIDE).data);
  } catch {
    return null;
  }
}

function sampleText(emoji: string): string | null {
  return sampleCanvas((context) => {
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.font = `${SIDE - 4}px "Twemoji Mozilla", "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif`;
    context.fillText(emoji, SIDE / 2, SIDE / 2 + 1);
  });
}

function sampleImage(url: string): Promise<string | null> {
  return new Promise((resolve) => {
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.decoding = "async";
    image.onload = () => resolve(sampleCanvas((context) => context.drawImage(image, 0, 0, SIDE, SIDE)));
    image.onerror = () => resolve(null);
    image.src = url;
  });
}

export function superColor(emoji: string, imageUrl: string | null): Promise<string> {
  restore();
  const cached = known.get(emoji);
  if (cached !== undefined) {
    return Promise.resolve(cached);
  }
  const running = pending.get(emoji);
  if (running !== undefined) {
    return running;
  }
  const work = (imageUrl === null ? Promise.resolve(sampleText(emoji)) : sampleImage(imageUrl)).then((sampled) => {
    const color = sampled ?? fallbackColor(emoji);
    known.set(emoji, color);
    pending.delete(emoji);
    persist();
    return color;
  });
  pending.set(emoji, work);
  return work;
}
