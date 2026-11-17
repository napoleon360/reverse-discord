export const WAVEFORM_BARS = 64;
export const VOICE_NOTE_MAX_MS = 20 * 60 * 1000;
export const VOICE_NOTE_MIN_MS = 300;

const BASE64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

export function downsample(levels: readonly number[], count: number): number[] {
  if (levels.length === 0 || count <= 0) {
    return [];
  }
  const bars: number[] = [];
  for (let bar = 0; bar < count; bar += 1) {
    const from = Math.floor((bar * levels.length) / count);
    const to = Math.max(from + 1, Math.floor(((bar + 1) * levels.length) / count));
    let peak = 0;
    for (let index = from; index < to && index < levels.length; index += 1) {
      peak = Math.max(peak, levels[index]);
    }
    bars.push(Math.min(Math.max(peak, 0), 1));
  }
  return bars;
}

export function encodeWaveform(values: readonly number[]): string {
  const bytes = values.map((value) => Math.round(Math.min(Math.max(value, 0), 1) * 255));
  let encoded = "";
  for (let index = 0; index < bytes.length; index += 3) {
    const [a, b, c] = [bytes[index], bytes[index + 1], bytes[index + 2]];
    const chunk = (a << 16) | ((b ?? 0) << 8) | (c ?? 0);
    encoded += BASE64[(chunk >> 18) & 63] + BASE64[(chunk >> 12) & 63];
    encoded += b === undefined ? "=" : BASE64[(chunk >> 6) & 63];
    encoded += c === undefined ? "=" : BASE64[chunk & 63];
  }
  return encoded;
}

export function decodeWaveform(encoded: string | null | undefined): number[] {
  if (typeof encoded !== "string" || encoded.length % 4 !== 0 || encoded.length === 0) {
    return [];
  }
  const values: number[] = [];
  for (let index = 0; index < encoded.length; index += 4) {
    const digits = encoded.slice(index, index + 4).split("");
    const known = digits.map((digit) => (digit === "=" ? 0 : BASE64.indexOf(digit)));
    if (known.some((digit) => digit < 0)) {
      return [];
    }
    const chunk = (known[0] << 18) | (known[1] << 12) | (known[2] << 6) | known[3];
    values.push(((chunk >> 16) & 255) / 255);
    if (digits[2] !== "=") {
      values.push(((chunk >> 8) & 255) / 255);
    }
    if (digits[3] !== "=") {
      values.push((chunk & 255) / 255);
    }
  }
  return values;
}

export function formatClock(milliseconds: number): string {
  const total = Math.max(Math.round(milliseconds / 1000), 0);
  const minutes = Math.floor(total / 60);
  return `${minutes}:${String(total % 60).padStart(2, "0")}`;
}
