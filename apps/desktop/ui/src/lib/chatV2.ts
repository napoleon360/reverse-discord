import type { Id } from "./api";

export const QUICK_DEFAULTS: readonly string[] = ["👍", "❤️", "😂"];
export const QUICK_COUNT = 3;
export const PLAYBACK_RATES: readonly number[] = [1, 1.5, 2];
export const TEXT_PREVIEW_MAX_BYTES = 256 * 1024;
export const TEXT_PREVIEW_LINES = 12;
export const WAVEFORM_DECODE_MAX_BYTES = 12 * 1024 * 1024;
export const ZOOM_WHEEL_STEP = 0.25;

const TEXT_LANGUAGES: Readonly<Record<string, string | null>> = {
  txt: null,
  log: null,
  json: "json",
  md: "markdown",
  rs: "rust",
  ts: "typescript",
  js: "javascript",
  py: "python",
  toml: "toml",
  yaml: "yaml",
  yml: "yaml",
  css: "css",
  html: "html",
};

export function rankQuick(
  ranked: readonly string[],
  used: Readonly<Record<string, number>>,
  count = QUICK_COUNT,
): string[] {
  const score = (emoji: string): number => {
    const place = ranked.indexOf(emoji);
    return (used[emoji] ?? 0) + (place < 0 ? 0 : ranked.length - place);
  };
  const order = [...new Set([...ranked, ...Object.keys(used), ...QUICK_DEFAULTS])];
  return order
    .map((emoji, index) => ({ emoji, index, weight: score(emoji) }))
    .sort((left, right) => right.weight - left.weight || left.index - right.index)
    .slice(0, count)
    .map((entry) => entry.emoji);
}

export function nextRate(rate: number): number {
  const index = PLAYBACK_RATES.indexOf(rate);
  return PLAYBACK_RATES[(index + 1) % PLAYBACK_RATES.length] ?? 1;
}

export function rateLabel(rate: number): string {
  return `${rate}x`;
}

export function waveformPeaks(samples: ArrayLike<number>, bars: number): number[] {
  if (bars <= 0) {
    return [];
  }
  const size = Math.max(Math.floor(samples.length / bars), 1);
  const peaks: number[] = [];
  let loudest = 0;
  for (let bar = 0; bar < bars; bar += 1) {
    let peak = 0;
    const start = bar * size;
    for (let index = start; index < Math.min(start + size, samples.length); index += 1) {
      peak = Math.max(peak, Math.abs(samples[index] ?? 0));
    }
    peaks.push(peak);
    loudest = Math.max(loudest, peak);
  }
  return peaks.map((peak) => (loudest === 0 ? 0.08 : Math.max(peak / loudest, 0.08)));
}

export function textPreviewLanguage(filename: string, size: number): string | null | undefined {
  const dot = filename.lastIndexOf(".");
  if (dot < 0 || size <= 0 || size > TEXT_PREVIEW_MAX_BYTES) {
    return undefined;
  }
  const extension = filename.slice(dot + 1).toLowerCase();
  return Object.prototype.hasOwnProperty.call(TEXT_LANGUAGES, extension) ? TEXT_LANGUAGES[extension] : undefined;
}

export function previewExcerpt(text: string, lines = TEXT_PREVIEW_LINES): { shown: string; hidden: number } {
  const all = text.replace(/\r\n?/g, "\n").replace(/\n$/, "").split("\n");
  return { shown: all.slice(0, lines).join("\n"), hidden: Math.max(all.length - lines, 0) };
}

export function wheelZoom(zoom: number, deltaY: number, min = 1, max = 4): number {
  const next = zoom + (deltaY < 0 ? ZOOM_WHEEL_STEP : -ZOOM_WHEEL_STEP);
  return Math.min(Math.max(Math.round(next * 100) / 100, min), max);
}

export function galleryPosition(index: number, count: number): string {
  return count <= 1 ? "" : `${index + 1} / ${count}`;
}

function hostOf(raw: string): string | null {
  const candidate = /^[a-z][a-z0-9+.-]*:\/\//i.test(raw.trim()) ? raw.trim() : `https://${raw.trim()}`;
  try {
    const url = new URL(candidate);
    return url.hostname.includes(".") ? url.hostname.toLowerCase().replace(/^www\./, "") : null;
  } catch {
    return null;
  }
}

export function maskedLinkMismatch(label: string, href: string): boolean {
  const shown = /\s/.test(label.trim()) ? null : hostOf(label);
  const target = hostOf(href);
  return shown !== null && target !== null && shown !== target;
}

export function linkHost(href: string): string {
  try {
    return new URL(href).host;
  } catch {
    return href;
  }
}

export function dropLabel(place: string | null): string {
  return place === null || place === "" ? "Déposez pour envoyer" : `Déposez pour envoyer dans ${place}`;
}
