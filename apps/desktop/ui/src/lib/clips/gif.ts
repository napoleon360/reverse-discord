export const GIF_MAX_MS = 6_000;
export const GIF_FPS = 12;
export const GIF_WIDTH = 480;

type Box = { colors: number[]; weight: number };

const MAX_CODE = 4_096;

export function reduce(rgba: Uint8ClampedArray, colors: number): { palette: Uint8Array; indexes: Uint8Array } {
  const counts = new Uint32Array(32_768);
  const pixels = rgba.length / 4;
  for (let index = 0; index < pixels; index += 1) {
    const slot = shade(rgba, index);
    counts[slot] = (counts[slot] ?? 0) + 1;
  }
  const present: number[] = [];
  for (let slot = 0; slot < counts.length; slot += 1) {
    if ((counts[slot] ?? 0) > 0) {
      present.push(slot);
    }
  }
  const boxes: Box[] = [boxOf(present, counts)];
  while (boxes.length < colors) {
    const widest = boxes.reduce((best, box, index) => (spread(box) * Math.sqrt(box.weight) > spread(boxes[best]) * Math.sqrt(boxes[best]?.weight ?? 0) ? index : best), 0);
    const box = boxes[widest];
    if (box === undefined || box.colors.length < 2) {
      break;
    }
    const [low, high] = split(box, counts);
    boxes.splice(widest, 1, low, high);
  }
  const palette = new Uint8Array(colors * 3);
  const lookup = new Uint8Array(32_768);
  boxes.forEach((box, entry) => {
    let red = 0;
    let green = 0;
    let blue = 0;
    for (const slot of box.colors) {
      const count = counts[slot] ?? 0;
      red += (slot >> 10) * count;
      green += ((slot >> 5) & 31) * count;
      blue += (slot & 31) * count;
      lookup[slot] = entry;
    }
    const weight = Math.max(1, box.weight);
    palette[entry * 3] = Math.round((red / weight) * (255 / 31));
    palette[entry * 3 + 1] = Math.round((green / weight) * (255 / 31));
    palette[entry * 3 + 2] = Math.round((blue / weight) * (255 / 31));
  });
  const indexes = new Uint8Array(pixels);
  for (let index = 0; index < pixels; index += 1) {
    indexes[index] = lookup[shade(rgba, index)] ?? 0;
  }
  return { palette, indexes };
}

function shade(rgba: Uint8ClampedArray, pixel: number): number {
  const at = pixel * 4;
  return (((rgba[at] ?? 0) >> 3) << 10) | (((rgba[at + 1] ?? 0) >> 3) << 5) | ((rgba[at + 2] ?? 0) >> 3);
}

function boxOf(colors: number[], counts: Uint32Array): Box {
  return { colors, weight: colors.reduce((sum, slot) => sum + (counts[slot] ?? 0), 0) };
}

function ranges(box: Box | undefined): [number, number, number] {
  const low = [31, 31, 31];
  const high = [0, 0, 0];
  for (const slot of box?.colors ?? []) {
    [slot >> 10, (slot >> 5) & 31, slot & 31].forEach((value, axis) => {
      low[axis] = Math.min(low[axis] ?? 31, value);
      high[axis] = Math.max(high[axis] ?? 0, value);
    });
  }
  return [(high[0] ?? 0) - (low[0] ?? 0), (high[1] ?? 0) - (low[1] ?? 0), (high[2] ?? 0) - (low[2] ?? 0)];
}

function spread(box: Box | undefined): number {
  return box === undefined || box.colors.length < 2 ? 0 : Math.max(...ranges(box));
}

function split(box: Box, counts: Uint32Array): [Box, Box] {
  const [red, green, blue] = ranges(box);
  const shift = red >= green && red >= blue ? 10 : green >= blue ? 5 : 0;
  const sorted = [...box.colors].sort((left, right) => ((left >> shift) & 31) - ((right >> shift) & 31) || left - right);
  let seen = 0;
  let cut = 1;
  for (let index = 0; index < sorted.length - 1; index += 1) {
    seen += counts[sorted[index] ?? 0] ?? 0;
    cut = index + 1;
    if (seen >= box.weight / 2) {
      break;
    }
  }
  return [boxOf(sorted.slice(0, cut), counts), boxOf(sorted.slice(cut), counts)];
}

export function compress(indexes: Uint8Array, depth: number): Uint8Array {
  const clear = 1 << depth;
  const out: number[] = [];
  let bits = 0;
  let held = 0;
  let width = depth + 1;
  let next = clear + 2;
  let codes = new Map<number, number>();
  const write = (code: number): void => {
    held |= code << bits;
    bits += width;
    while (bits >= 8) {
      out.push(held & 255);
      held >>>= 8;
      bits -= 8;
    }
  };
  write(clear);
  let prefix = indexes[0] ?? 0;
  for (let index = 1; index < indexes.length; index += 1) {
    const value = indexes[index] ?? 0;
    const key = prefix * 256 + value;
    const known = codes.get(key);
    if (known !== undefined) {
      prefix = known;
      continue;
    }
    write(prefix);
    if (next < MAX_CODE) {
      codes.set(key, next);
      if (next === 1 << width && width < 12) {
        width += 1;
      }
      next += 1;
    } else {
      write(clear);
      codes = new Map();
      width = depth + 1;
      next = clear + 2;
    }
    prefix = value;
  }
  write(prefix);
  write(clear + 1);
  if (bits > 0) {
    out.push(held & 255);
  }
  return Uint8Array.from(out);
}

export class GifWriter {
  private readonly parts: Uint8Array[] = [];
  private readonly width: number;
  private readonly height: number;
  private previous: Uint8ClampedArray | null = null;

  constructor(width: number, height: number) {
    this.width = width;
    this.height = height;
    this.parts.push(
      new TextEncoder().encode("GIF89a"),
      Uint8Array.of(width & 255, width >> 8, height & 255, height >> 8, 0x70, 0, 0),
      Uint8Array.of(0x21, 0xff, 11, ...new TextEncoder().encode("NETSCAPE2.0"), 3, 1, 0, 0, 0),
    );
  }

  add(rgba: Uint8ClampedArray, delayMs: number): void {
    const { palette, indexes } = reduce(rgba, 255);
    const table = new Uint8Array(768);
    table.set(palette);
    const former = this.previous;
    if (former !== null) {
      for (let index = 0; index < indexes.length; index += 1) {
        const at = index * 4;
        if (rgba[at] === former[at] && rgba[at + 1] === former[at + 1] && rgba[at + 2] === former[at + 2]) {
          indexes[index] = 255;
        }
      }
    }
    this.previous = rgba.slice();
    const delay = Math.max(2, Math.round(delayMs / 10));
    this.parts.push(
      Uint8Array.of(0x21, 0xf9, 4, 0x05, delay & 255, delay >> 8, 255, 0),
      Uint8Array.of(0x2c, 0, 0, 0, 0, this.width & 255, this.width >> 8, this.height & 255, this.height >> 8, 0x87),
      table,
      Uint8Array.of(8),
    );
    const packed = compress(indexes, 8);
    for (let offset = 0; offset < packed.length; offset += 255) {
      const block = packed.subarray(offset, offset + 255);
      this.parts.push(Uint8Array.of(block.length), block);
    }
    this.parts.push(Uint8Array.of(0));
  }

  finish(): Blob {
    return new Blob([...(this.parts as Uint8Array<ArrayBuffer>[]), Uint8Array.of(0x3b)], { type: "image/gif" });
  }
}
