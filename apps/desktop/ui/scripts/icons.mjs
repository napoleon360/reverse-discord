import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "public");
const DESKTOP = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "src-tauri", "icons");
const DESKTOP_ICO_SIZES = [16, 32, 48, 64, 128, 256];
const DESKTOP_PNG_SIZES = [
  ["32x32.png", 32],
  ["64x64.png", 64],
  ["128x128.png", 128],
  ["128x128@2x.png", 256],
  ["icon.png", 512],
];
const CANVAS = 512;
const CORNER = 112;
const SAMPLES = 4;
const FROM = [0x4f, 0x46, 0xe5];
const TO = [0x7c, 0x3a, 0xed];
const INK = [0xff, 0xff, 0xff];
const DOT = [0x4f, 0x46, 0xe5];
const BUBBLE = { x0: 104, y0: 124, x1: 408, y1: 344, radius: 72 };
const TAIL = [
  [150, 300],
  [150, 412],
  [262, 330],
];
const DOTS = [
  { x: 184, y: 234, radius: 28 },
  { x: 256, y: 234, radius: 28 },
  { x: 328, y: 234, radius: 28 },
];

function insideRoundedRect(x, y, box) {
  if (x < box.x0 || x > box.x1 || y < box.y0 || y > box.y1) {
    return false;
  }
  const cx = Math.min(Math.max(x, box.x0 + box.radius), box.x1 - box.radius);
  const cy = Math.min(Math.max(y, box.y0 + box.radius), box.y1 - box.radius);
  return (x - cx) ** 2 + (y - cy) ** 2 <= box.radius ** 2;
}

function edge(a, b, x, y) {
  return (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
}

function insideTriangle(x, y, [a, b, c]) {
  const first = edge(a, b, x, y);
  const second = edge(b, c, x, y);
  const third = edge(c, a, x, y);
  return (first >= 0 && second >= 0 && third >= 0) || (first <= 0 && second <= 0 && third <= 0);
}

function insideCircle(x, y, circle) {
  return (x - circle.x) ** 2 + (y - circle.y) ** 2 <= circle.radius ** 2;
}

function background(x, y) {
  const t = Math.min(Math.max((x + y) / (2 * CANVAS), 0), 1);
  return FROM.map((channel, index) => channel + (TO[index] - channel) * t);
}

function sample(x, y, options) {
  const rounded = options.rounded
    ? insideRoundedRect(x, y, { x0: 0, y0: 0, x1: CANVAS, y1: CANVAS, radius: CORNER })
    : x >= 0 && x <= CANVAS && y >= 0 && y <= CANVAS;
  if (!rounded) {
    return null;
  }
  const center = CANVAS / 2;
  const gx = center + (x - center) / options.scale;
  const gy = center + (y - center) / options.scale;
  if (DOTS.some((dot) => insideCircle(gx, gy, dot))) {
    return DOT;
  }
  if (insideRoundedRect(gx, gy, BUBBLE) || insideTriangle(gx, gy, TAIL)) {
    return INK;
  }
  return background(x, y);
}

function render(size, options) {
  const pixels = Buffer.alloc(size * size * 4);
  const step = CANVAS / size;
  for (let row = 0; row < size; row += 1) {
    for (let column = 0; column < size; column += 1) {
      const sum = [0, 0, 0, 0];
      for (let sy = 0; sy < SAMPLES; sy += 1) {
        for (let sx = 0; sx < SAMPLES; sx += 1) {
          const x = (column + (sx + 0.5) / SAMPLES) * step;
          const y = (row + (sy + 0.5) / SAMPLES) * step;
          const color = sample(x, y, options);
          if (color !== null) {
            sum[0] += color[0];
            sum[1] += color[1];
            sum[2] += color[2];
            sum[3] += 1;
          }
        }
      }
      const offset = (row * size + column) * 4;
      const covered = sum[3];
      if (covered > 0) {
        pixels[offset] = Math.round(sum[0] / covered);
        pixels[offset + 1] = Math.round(sum[1] / covered);
        pixels[offset + 2] = Math.round(sum[2] / covered);
        pixels[offset + 3] = Math.round((covered / (SAMPLES * SAMPLES)) * 255);
      }
    }
  }
  return pixels;
}

const CRC_TABLE = Array.from({ length: 256 }, (_, index) => {
  let value = index;
  for (let bit = 0; bit < 8; bit += 1) {
    value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  }
  return value >>> 0;
});

function crc32(bytes) {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc = CRC_TABLE[(crc ^ byte) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(data.length, 0);
  head.write(type, 4, "ascii");
  const tail = Buffer.alloc(4);
  tail.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])), 0);
  return Buffer.concat([head, data, tail]);
}

function png(size, options) {
  const pixels = render(size, options);
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header[8] = 8;
  header[9] = 6;
  const rows = Buffer.alloc(size * (size * 4 + 1));
  for (let row = 0; row < size; row += 1) {
    const start = row * (size * 4 + 1);
    rows[start] = 0;
    pixels.copy(rows, start + 1, row * size * 4, (row + 1) * size * 4);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(rows, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

function ico(sizes) {
  const images = sizes.map((size) => png(size, { rounded: true, scale: 1 }));
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = 6 + sizes.length * 16;
  const entries = sizes.map((size, index) => {
    const entry = Buffer.alloc(16);
    entry[0] = size >= 256 ? 0 : size;
    entry[1] = size >= 256 ? 0 : size;
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(images[index].length, 8);
    entry.writeUInt32LE(offset, 12);
    offset += images[index].length;
    return entry;
  });
  return Buffer.concat([header, ...entries, ...images]);
}

function bitmap(size) {
  const pixels = render(size, { rounded: true, scale: 1 });
  const maskStride = Math.ceil(size / 32) * 4;
  const header = Buffer.alloc(40);
  header.writeUInt32LE(40, 0);
  header.writeInt32LE(size, 4);
  header.writeInt32LE(size * 2, 8);
  header.writeUInt16LE(1, 12);
  header.writeUInt16LE(32, 14);
  header.writeUInt32LE(size * size * 4 + maskStride * size, 20);
  const colors = Buffer.alloc(size * size * 4);
  for (let row = 0; row < size; row += 1) {
    const source = (size - 1 - row) * size * 4;
    for (let column = 0; column < size; column += 1) {
      const from = source + column * 4;
      const to = (row * size + column) * 4;
      colors[to] = pixels[from + 2];
      colors[to + 1] = pixels[from + 1];
      colors[to + 2] = pixels[from];
      colors[to + 3] = pixels[from + 3];
    }
  }
  return Buffer.concat([header, colors, Buffer.alloc(maskStride * size)]);
}

function desktopIco(sizes) {
  const images = sizes.map((size) =>
    size >= 256 ? png(size, { rounded: true, scale: 1 }) : bitmap(size),
  );
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = 6 + sizes.length * 16;
  const entries = sizes.map((size, index) => {
    const entry = Buffer.alloc(16);
    entry[0] = size >= 256 ? 0 : size;
    entry[1] = size >= 256 ? 0 : size;
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(images[index].length, 8);
    entry.writeUInt32LE(offset, 12);
    offset += images[index].length;
    return entry;
  });
  return Buffer.concat([header, ...entries, ...images]);
}

function svg() {
  const tail = TAIL.map(([x, y]) => `${x} ${y}`).join(" ");
  const dots = DOTS.map(
    (dot) => `<circle cx="${dot.x}" cy="${dot.y}" r="${dot.radius}" fill="#4f46e5"/>`,
  ).join("");
  const width = BUBBLE.x1 - BUBBLE.x0;
  const height = BUBBLE.y1 - BUBBLE.y0;
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${CANVAS} ${CANVAS}">`,
    `<defs><linearGradient id="brand" x1="0" y1="0" x2="1" y2="1">`,
    `<stop offset="0" stop-color="#4f46e5"/><stop offset="1" stop-color="#7c3aed"/>`,
    `</linearGradient></defs>`,
    `<rect width="${CANVAS}" height="${CANVAS}" rx="${CORNER}" fill="url(#brand)"/>`,
    `<rect x="${BUBBLE.x0}" y="${BUBBLE.y0}" width="${width}" height="${height}" rx="${BUBBLE.radius}" fill="#fff"/>`,
    `<polygon points="${tail}" fill="#fff"/>`,
    dots,
    `</svg>`,
    "",
  ].join("");
}

mkdirSync(join(ROOT, "icons"), { recursive: true });
writeFileSync(join(ROOT, "favicon.svg"), svg());
writeFileSync(join(ROOT, "favicon.ico"), ico([16, 32, 48]));
writeFileSync(join(ROOT, "icons", "icon-192.png"), png(192, { rounded: true, scale: 1 }));
writeFileSync(join(ROOT, "icons", "icon-512.png"), png(512, { rounded: true, scale: 1 }));
writeFileSync(join(ROOT, "icons", "maskable-512.png"), png(512, { rounded: false, scale: 0.8 }));
writeFileSync(join(ROOT, "icons", "apple-touch-icon.png"), png(180, { rounded: false, scale: 0.86 }));
mkdirSync(DESKTOP, { recursive: true });
writeFileSync(join(DESKTOP, "icon.ico"), desktopIco(DESKTOP_ICO_SIZES));
for (const [name, size] of DESKTOP_PNG_SIZES) {
  writeFileSync(join(DESKTOP, name), png(size, { rounded: true, scale: 1 }));
}
