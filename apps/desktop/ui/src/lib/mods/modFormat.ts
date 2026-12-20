export const MOD_FORMAT = 1;
export const MOD_EXTENSION = ".rcordmod";
export const ARCHIVE_MAX_BYTES = 16 * 1024 * 1024;
export const ENTRIES_MAX = 100;
export const RATIO_MAX = 20;
export const RATIO_FLOOR_BYTES = 1024;
export const UNPACKED_MAX_BYTES = 15 * 1024 * 1024;
export const MANIFEST_MAX_BYTES = 64 * 1024;
export const SOUND_MAX_BYTES = 1024 * 1024;
export const RING_MAX_BYTES = 2 * 1024 * 1024;
export const CODE_MAX_BYTES = 256 * 1024;
export const PREVIEW_MAX_BYTES = 512 * 1024;
export const SOUND_MAX_SECONDS = 10;
export const RING_MAX_SECONDS = 15;
export const RING_SOUND_ID = "call.incoming";
export const PATH_MAX_BYTES = 128;
export const PATH_DEPTH_MAX = 4;
export const NAME_MAX = 64;
export const DESCRIPTION_MAX = 280;
export const STYLES_MAX = 16;
export const PERMISSIONS_MAX = 16;
export const JSON_DEPTH_MAX = 32;
export const MOD_CLASSES = ["theme", "soundpack", "plugin"] as const;
export const KNOWN_PERMISSIONS: readonly string[] = [
  "sounds:override",
  "theme:css",
  "ui:toolbar-button",
  "ui:sidebar-panel",
  "ui:status-badge",
  "commands:register",
  "events:voice",
  "events:presence",
  "events:activity",
  "events:ui",
  "storage:local",
  "notifications:toast",
];
export const SOUND_EXTENSIONS: readonly string[] = ["ogg", "opus", "webm", "m4a", "mp4", "mp3", "wav"];
export const PREVIEW_EXTENSIONS: readonly string[] = ["png", "jpg", "jpeg", "webp"];

export type ModClass = (typeof MOD_CLASSES)[number];

export type ModErrorCode =
  | "archive-size"
  | "zip-invalid"
  | "zip-unsupported"
  | "entry-count"
  | "path-invalid"
  | "symlink"
  | "nested-archive"
  | "duplicate-entry"
  | "ratio"
  | "unpacked-size"
  | "manifest-missing"
  | "manifest-invalid"
  | "class-unknown"
  | "permission-unknown"
  | "permission-forbidden"
  | "file-unlisted"
  | "file-missing"
  | "hash-mismatch"
  | "file-size"
  | "type-forbidden"
  | "sound-unknown"
  | "audio-format"
  | "audio-duration"
  | "image-format"
  | "text-encoding"
  | "css-import"
  | "css-url"
  | "css-script"
  | "css-forbidden"
  | "css-sensitive"
  | "css-protected"
  | "css-at-rule"
  | "css-syntax";

export type AudioContainer = "ogg-opus" | "ogg-vorbis" | "webm" | "mp4" | "mp3" | "wav";

export type AudioProbe = { container: AudioContainer; duration: number };

export type ManifestFile = { path: string; sha256: string; size: number };

export type ModManifest = {
  format: number;
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  class: ModClass;
  permissions: string[];
  files: ManifestFile[];
  sounds: Record<string, string>;
  styles: string[];
  preview: string | null;
  main: string | null;
};

export type VerifiedSound = { id: string; path: string; container: AudioContainer; duration: number; bytes: Uint8Array };

export type VerifiedMod = {
  manifest: ModManifest;
  sha256: string;
  bytes: number;
  unpacked: number;
  sounds: VerifiedSound[];
  styles: { path: string; css: string }[];
  preview: { path: string; type: string; bytes: Uint8Array } | null;
  code: string | null;
};

export type ModVerdict = { ok: true; mod: VerifiedMod } | { ok: false; code: ModErrorCode; detail: string };

export type CssChecker = (css: string) => readonly string[];

export type VerifyDeps = { css: CssChecker; soundIds: ReadonlySet<string> };

export type ArchiveFile = { path: string; bytes: Uint8Array; compress: boolean };

type Entry = {
  name: string;
  method: number;
  flags: number;
  crc: number;
  compressed: number;
  size: number;
  offset: number;
  dataStart: number;
  directory: boolean;
};

class Refusal {
  code: ModErrorCode;
  detail: string;
  constructor(code: ModErrorCode, detail: string) {
    this.code = code;
    this.detail = detail;
  }
}

function refuse(code: ModErrorCode, detail: string): never {
  throw new Refusal(code, detail);
}

const CSS_CODES: Readonly<Record<string, ModErrorCode>> = {
  import: "css-import",
  "network-url": "css-url",
  "unsafe-url": "css-url",
  "font-face": "css-url",
  "script-scheme": "css-script",
  expression: "css-forbidden",
  behavior: "css-forbidden",
  binding: "css-forbidden",
  "sensitive-selector": "css-sensitive",
  protected: "css-protected",
  "at-rule": "css-at-rule",
  syntax: "css-syntax",
  budget: "file-size",
};

let crcTable: Uint32Array | null = null;

export function crc32(bytes: Uint8Array): number {
  if (crcTable === null) {
    crcTable = new Uint32Array(256);
    for (let n = 0; n < 256; n += 1) {
      let c = n;
      for (let k = 0; k < 8; k += 1) {
        c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      }
      crcTable[n] = c >>> 0;
    }
  }
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc = crcTable[(crc ^ byte) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

export async function sha256Hex(bytes: Uint8Array): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", bytes as Uint8Array<ArrayBuffer>);
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function u16(bytes: Uint8Array, at: number): number {
  if (at < 0 || at + 2 > bytes.length) {
    refuse("zip-invalid", "lecture hors de l'archive");
  }
  return bytes[at] | (bytes[at + 1] << 8);
}

function u32(bytes: Uint8Array, at: number): number {
  if (at < 0 || at + 4 > bytes.length) {
    refuse("zip-invalid", "lecture hors de l'archive");
  }
  return (bytes[at] | (bytes[at + 1] << 8) | (bytes[at + 2] << 16) | (bytes[at + 3] << 24)) >>> 0;
}

function sameBytes(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) {
    return false;
  }
  for (let index = 0; index < a.length; index += 1) {
    if (a[index] !== b[index]) {
      return false;
    }
  }
  return true;
}

function startsWith(bytes: Uint8Array, prefix: readonly number[], at = 0): boolean {
  if (at + prefix.length > bytes.length) {
    return false;
  }
  return prefix.every((value, index) => bytes[at + index] === value);
}

function ascii(bytes: Uint8Array, at: number, length: number): string {
  if (at + length > bytes.length) {
    return "";
  }
  return String.fromCharCode(...bytes.subarray(at, at + length));
}

const NESTED_EXTENSIONS = new Set(["zip", "rcordmod", "jar", "7z", "rar", "gz", "tgz", "tar", "bz2", "xz", "zst", "cab", "apk", "war"]);

export function extensionOf(path: string): string {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const dot = name.lastIndexOf(".");
  return dot <= 0 ? "" : name.slice(dot + 1).toLowerCase();
}

export function looksLikeArchive(bytes: Uint8Array): boolean {
  return (
    startsWith(bytes, [0x50, 0x4b, 0x03, 0x04]) ||
    startsWith(bytes, [0x50, 0x4b, 0x05, 0x06]) ||
    startsWith(bytes, [0x50, 0x4b, 0x07, 0x08]) ||
    startsWith(bytes, [0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c]) ||
    startsWith(bytes, [0x52, 0x61, 0x72, 0x21]) ||
    startsWith(bytes, [0x1f, 0x8b]) ||
    startsWith(bytes, [0x42, 0x5a, 0x68]) ||
    startsWith(bytes, [0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00]) ||
    startsWith(bytes, [0x28, 0xb5, 0x2f, 0xfd]) ||
    startsWith(bytes, [0x4d, 0x53, 0x43, 0x46]) ||
    ascii(bytes, 257, 5) === "ustar"
  );
}

export function pathIssue(path: string): boolean {
  const size = new TextEncoder().encode(path).length;
  if (size === 0 || size > PATH_MAX_BYTES) {
    return true;
  }
  if (!/^[A-Za-z0-9._/-]+$/.test(path)) {
    return true;
  }
  const segments = path.split("/");
  if (segments.length > PATH_DEPTH_MAX) {
    return true;
  }
  return segments.some((segment) => segment === "" || segment === "." || segment === ".." || segment.startsWith("."));
}

function readEntries(bytes: Uint8Array): Entry[] {
  if (bytes.length > ARCHIVE_MAX_BYTES) {
    refuse("archive-size", `${bytes.length} octets`);
  }
  if (bytes.length < 22) {
    refuse("zip-invalid", "archive trop courte");
  }
  const end = bytes.length - 22;
  if (u32(bytes, end) !== 0x06054b50) {
    refuse("zip-invalid", "fin de répertoire central absente ou suivie de données");
  }
  const disk = u16(bytes, end + 4);
  const cdDisk = u16(bytes, end + 6);
  const onDisk = u16(bytes, end + 8);
  const total = u16(bytes, end + 10);
  const cdSize = u32(bytes, end + 12);
  const cdOffset = u32(bytes, end + 16);
  const comment = u16(bytes, end + 20);
  if (total === 0xffff || cdSize === 0xffffffff || cdOffset === 0xffffffff) {
    refuse("zip-unsupported", "ZIP64");
  }
  if (disk !== 0 || cdDisk !== 0 || onDisk !== total || comment !== 0) {
    refuse("zip-unsupported", "archive en plusieurs volumes ou commentée");
  }
  if (total > ENTRIES_MAX) {
    refuse("entry-count", `${total} entrées`);
  }
  if (total === 0) {
    refuse("manifest-missing", "archive vide");
  }
  if (cdOffset + cdSize !== end) {
    refuse("zip-invalid", "répertoire central mal placé");
  }
  const entries: Entry[] = [];
  const names = new Set<string>();
  const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
  let cursor = cdOffset;
  for (let index = 0; index < total; index += 1) {
    if (u32(bytes, cursor) !== 0x02014b50) {
      refuse("zip-invalid", "entrée du répertoire central illisible");
    }
    const madeBy = u16(bytes, cursor + 4);
    const flags = u16(bytes, cursor + 8);
    const method = u16(bytes, cursor + 10);
    const crc = u32(bytes, cursor + 16);
    const compressed = u32(bytes, cursor + 20);
    const size = u32(bytes, cursor + 24);
    const nameLength = u16(bytes, cursor + 28);
    const extraLength = u16(bytes, cursor + 30);
    const commentLength = u16(bytes, cursor + 32);
    const startDisk = u16(bytes, cursor + 34);
    const external = u32(bytes, cursor + 38);
    const offset = u32(bytes, cursor + 42);
    const nameEnd = cursor + 46 + nameLength;
    if (nameEnd > end) {
      refuse("zip-invalid", "nom d'entrée hors de l'archive");
    }
    const rawName = bytes.subarray(cursor + 46, nameEnd);
    cursor = nameEnd + extraLength + commentLength;
    if (cursor > end) {
      refuse("zip-invalid", "entrée hors du répertoire central");
    }
    if (compressed === 0xffffffff || size === 0xffffffff || offset === 0xffffffff || startDisk !== 0) {
      refuse("zip-unsupported", "ZIP64");
    }
    if ((flags & 0x0001) !== 0 || (flags & 0x0040) !== 0) {
      refuse("zip-unsupported", "entrée chiffrée");
    }
    if ((flags & 0x0008) !== 0) {
      refuse("zip-unsupported", "descripteur de données");
    }
    if ((flags & ~0x0806) !== 0) {
      refuse("zip-unsupported", "indicateurs inconnus");
    }
    if (method !== 0 && method !== 8) {
      refuse("zip-unsupported", `méthode ${method}`);
    }
    let name: string;
    try {
      name = decoder.decode(rawName);
    } catch {
      refuse("path-invalid", "nom non UTF-8");
    }
    const directory = name.endsWith("/");
    const path = directory ? name.slice(0, -1) : name;
    if (pathIssue(path)) {
      refuse("path-invalid", name.slice(0, PATH_MAX_BYTES));
    }
    const host = madeBy >>> 8;
    const kind = (external >>> 16) & 0xf000;
    if (host === 3 && kind === 0xa000) {
      refuse("symlink", path);
    }
    if (host === 3 && kind !== 0 && kind !== 0x8000 && kind !== 0x4000) {
      refuse("symlink", path);
    }
    if (directory && (size !== 0 || compressed > 2)) {
      refuse("zip-invalid", `dossier ${path} avec un contenu`);
    }
    const key = name.toLowerCase();
    if (names.has(key)) {
      refuse("duplicate-entry", path);
    }
    names.add(key);
    if (!directory && NESTED_EXTENSIONS.has(extensionOf(path))) {
      refuse("nested-archive", path);
    }
    entries.push({ name: path, method, flags, crc, compressed, size, offset, dataStart: 0, directory });
  }
  if (cursor !== end) {
    refuse("zip-invalid", "répertoire central de taille incohérente");
  }
  const ordered = [...entries].sort((a, b) => a.offset - b.offset);
  let expected = 0;
  for (const entry of ordered) {
    if (entry.offset !== expected) {
      refuse("zip-invalid", "données hors des entrées déclarées");
    }
    if (u32(bytes, entry.offset) !== 0x04034b50) {
      refuse("zip-invalid", "en-tête local illisible");
    }
    const flags = u16(bytes, entry.offset + 6);
    const method = u16(bytes, entry.offset + 8);
    const crc = u32(bytes, entry.offset + 14);
    const compressed = u32(bytes, entry.offset + 18);
    const size = u32(bytes, entry.offset + 22);
    const nameLength = u16(bytes, entry.offset + 26);
    const extraLength = u16(bytes, entry.offset + 28);
    const localName = bytes.subarray(entry.offset + 30, entry.offset + 30 + nameLength);
    const centralName = new TextEncoder().encode(entry.directory ? `${entry.name}/` : entry.name);
    if (
      flags !== entry.flags ||
      method !== entry.method ||
      crc !== entry.crc ||
      compressed !== entry.compressed ||
      size !== entry.size ||
      !sameBytes(localName, centralName)
    ) {
      refuse("zip-invalid", `en-tête local de ${entry.name} différent du répertoire central`);
    }
    entry.dataStart = entry.offset + 30 + nameLength + extraLength;
    expected = entry.dataStart + entry.compressed;
    if (expected > cdOffset) {
      refuse("zip-invalid", `${entry.name} déborde sur le répertoire central`);
    }
  }
  if (expected !== cdOffset) {
    refuse("zip-invalid", "données hors des entrées déclarées");
  }
  let unpacked = 0;
  let packed = 0;
  for (const entry of entries) {
    if (entry.method === 0 && entry.compressed !== entry.size) {
      refuse("zip-invalid", `${entry.name} : taille stockée incohérente`);
    }
    if (entry.size > UNPACKED_MAX_BYTES) {
      refuse("unpacked-size", entry.name);
    }
    if (entry.size > RATIO_FLOOR_BYTES && entry.size > entry.compressed * RATIO_MAX) {
      refuse("ratio", entry.name);
    }
    unpacked += entry.size;
    packed += entry.compressed;
  }
  if (unpacked > UNPACKED_MAX_BYTES) {
    refuse("unpacked-size", `${unpacked} octets`);
  }
  if (unpacked > RATIO_FLOOR_BYTES && unpacked > packed * RATIO_MAX) {
    refuse("ratio", "archive entière");
  }
  return entries;
}

const LENGTH_BASE = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASE = [
  1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const CODE_ORDER = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

type Huffman = { counts: Uint16Array; symbols: Uint16Array };

class BitReader {
  private readonly input: Uint8Array;
  private index = 0;
  private bits = 0;
  private count = 0;

  constructor(input: Uint8Array) {
    this.input = input;
  }

  bit(): number {
    if (this.count === 0) {
      if (this.index >= this.input.length) {
        refuse("zip-invalid", "flux deflate tronqué");
      }
      this.bits = this.input[this.index];
      this.index += 1;
      this.count = 8;
    }
    const value = this.bits & 1;
    this.bits >>>= 1;
    this.count -= 1;
    return value;
  }

  read(width: number): number {
    let value = 0;
    for (let shift = 0; shift < width; shift += 1) {
      value |= this.bit() << shift;
    }
    return value;
  }

  align(): void {
    this.bits = 0;
    this.count = 0;
  }

  byte(): number {
    if (this.index >= this.input.length) {
      refuse("zip-invalid", "flux deflate tronqué");
    }
    const value = this.input[this.index];
    this.index += 1;
    return value;
  }

  consumed(): number {
    return this.index;
  }
}

function huffman(lengths: ArrayLike<number>, offset: number, size: number): Huffman {
  const counts = new Uint16Array(16);
  const symbols = new Uint16Array(size);
  for (let symbol = 0; symbol < size; symbol += 1) {
    counts[lengths[offset + symbol]] += 1;
  }
  counts[0] = 0;
  let left = 1;
  for (let length = 1; length < 16; length += 1) {
    left = left * 2 - counts[length];
    if (left < 0) {
      refuse("zip-invalid", "table de Huffman invalide");
    }
  }
  const next = new Uint16Array(16);
  for (let length = 1; length < 15; length += 1) {
    next[length + 1] = next[length] + counts[length];
  }
  for (let symbol = 0; symbol < size; symbol += 1) {
    const length = lengths[offset + symbol];
    if (length !== 0) {
      symbols[next[length]] = symbol;
      next[length] += 1;
    }
  }
  return { counts, symbols };
}

function decodeSymbol(reader: BitReader, table: Huffman): number {
  let code = 0;
  let first = 0;
  let index = 0;
  for (let length = 1; length < 16; length += 1) {
    code |= reader.bit();
    const count = table.counts[length];
    if (code - first < count) {
      return table.symbols[index + code - first];
    }
    index += count;
    first = (first + count) << 1;
    code <<= 1;
  }
  return refuse("zip-invalid", "code de Huffman invalide");
}

function fixedTables(): [Huffman, Huffman] {
  const lengths = new Uint8Array(320);
  lengths.fill(8, 0, 144);
  lengths.fill(9, 144, 256);
  lengths.fill(7, 256, 280);
  lengths.fill(8, 280, 288);
  lengths.fill(5, 288, 320);
  return [huffman(lengths, 0, 288), huffman(lengths, 288, 32)];
}

function dynamicTables(reader: BitReader): [Huffman, Huffman] {
  const literals = reader.read(5) + 257;
  const distances = reader.read(5) + 1;
  const codes = reader.read(4) + 4;
  if (literals > 286 || distances > 30) {
    refuse("zip-invalid", "en-tête de bloc deflate invalide");
  }
  const order = new Uint8Array(19);
  for (let index = 0; index < codes; index += 1) {
    order[CODE_ORDER[index]] = reader.read(3);
  }
  const codeTable = huffman(order, 0, 19);
  const lengths = new Uint8Array(literals + distances);
  let index = 0;
  while (index < literals + distances) {
    const symbol = decodeSymbol(reader, codeTable);
    if (symbol < 16) {
      lengths[index] = symbol;
      index += 1;
      continue;
    }
    let repeat = 0;
    let value = 0;
    if (symbol === 16) {
      if (index === 0) {
        refuse("zip-invalid", "répétition sans longueur précédente");
      }
      value = lengths[index - 1];
      repeat = 3 + reader.read(2);
    } else if (symbol === 17) {
      repeat = 3 + reader.read(3);
    } else {
      repeat = 11 + reader.read(7);
    }
    if (index + repeat > literals + distances) {
      refuse("zip-invalid", "longueurs de Huffman trop nombreuses");
    }
    lengths.fill(value, index, index + repeat);
    index += repeat;
  }
  if (lengths[256] === 0) {
    refuse("zip-invalid", "bloc deflate sans fin de bloc");
  }
  return [huffman(lengths, 0, literals), huffman(lengths, literals, distances)];
}

export function inflateStrict(input: Uint8Array, size: number): Uint8Array {
  const out = new Uint8Array(size);
  const reader = new BitReader(input);
  let at = 0;
  let last = 0;
  while (last === 0) {
    last = reader.bit();
    const kind = reader.read(2);
    if (kind === 0) {
      reader.align();
      const length = reader.byte() | (reader.byte() << 8);
      const check = reader.byte() | (reader.byte() << 8);
      if ((length ^ 0xffff) !== check) {
        refuse("zip-invalid", "bloc stocké incohérent");
      }
      if (at + length > size) {
        refuse("zip-invalid", "contenu plus grand que déclaré");
      }
      for (let index = 0; index < length; index += 1) {
        out[at] = reader.byte();
        at += 1;
      }
      continue;
    }
    if (kind === 3) {
      refuse("zip-invalid", "type de bloc deflate réservé");
    }
    const [literal, distance] = kind === 1 ? fixedTables() : dynamicTables(reader);
    for (;;) {
      const symbol = decodeSymbol(reader, literal);
      if (symbol < 256) {
        if (at >= size) {
          refuse("zip-invalid", "contenu plus grand que déclaré");
        }
        out[at] = symbol;
        at += 1;
        continue;
      }
      if (symbol === 256) {
        break;
      }
      const lengthIndex = symbol - 257;
      if (lengthIndex >= 29) {
        refuse("zip-invalid", "longueur deflate invalide");
      }
      const length = LENGTH_BASE[lengthIndex] + reader.read(LENGTH_EXTRA[lengthIndex]);
      const distanceIndex = decodeSymbol(reader, distance);
      if (distanceIndex >= 30) {
        refuse("zip-invalid", "distance deflate invalide");
      }
      const back = DISTANCE_BASE[distanceIndex] + reader.read(DISTANCE_EXTRA[distanceIndex]);
      if (back > at) {
        refuse("zip-invalid", "référence avant le début du fichier");
      }
      if (at + length > size) {
        refuse("zip-invalid", "contenu plus grand que déclaré");
      }
      for (let index = 0; index < length; index += 1) {
        out[at] = out[at - back];
        at += 1;
      }
    }
  }
  if (reader.consumed() !== input.length) {
    refuse("zip-invalid", "données après la fin du flux deflate");
  }
  if (at !== size) {
    refuse("zip-invalid", "contenu plus court que déclaré");
  }
  return out;
}

async function contentOf(bytes: Uint8Array, entry: Entry): Promise<Uint8Array> {
  const raw = bytes.subarray(entry.dataStart, entry.dataStart + entry.compressed);
  const data = entry.method === 0 ? raw : inflateStrict(raw, entry.size);
  if (data.length !== entry.size || crc32(data) !== entry.crc) {
    refuse("zip-invalid", `${entry.name} : contenu altéré`);
  }
  return data;
}

function cleanText(value: unknown, max: number, required: boolean): string {
  if (typeof value !== "string") {
    if (!required && value === undefined) {
      return "";
    }
    refuse("manifest-invalid", "texte attendu");
  }
  const trimmed = value.trim();
  if (/[\u0000-\u001f\u007f<>\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/.test(trimmed) || [...trimmed].length > max || (required && trimmed === "")) {
    refuse("manifest-invalid", "texte invalide");
  }
  return trimmed;
}

const MANIFEST_KEYS = new Set([
  "format",
  "id",
  "name",
  "version",
  "author",
  "description",
  "class",
  "permissions",
  "files",
  "sounds",
  "styles",
  "preview",
  "main",
]);

function loneSurrogate(value: unknown, depth: number): boolean {
  if (typeof value === "string") {
    return /[\uD800-\uDFFF]/u.test(value);
  }
  if (typeof value !== "object" || value === null) {
    return false;
  }
  if (depth > JSON_DEPTH_MAX) {
    return true;
  }
  return Object.entries(value).some(([key, item]) => loneSurrogate(key, depth + 1) || loneSurrogate(item, depth + 1));
}

export function parseManifest(text: string): ModManifest {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    refuse("manifest-invalid", "JSON illisible");
  }
  if (loneSurrogate(raw, 0)) {
    refuse("manifest-invalid", "JSON illisible");
  }
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
    refuse("manifest-invalid", "objet attendu");
  }
  const record = raw as Record<string, unknown>;
  for (const key of Object.keys(record)) {
    if (!MANIFEST_KEYS.has(key)) {
      refuse("manifest-invalid", `clé inconnue ${key.slice(0, 32)}`);
    }
  }
  if (record.format !== MOD_FORMAT) {
    refuse("manifest-invalid", "format");
  }
  const id = record.id;
  if (typeof id !== "string" || id.length < 3 || id.length > NAME_MAX || !/^[a-z0-9]+(?:[.-][a-z0-9]+)*$/.test(id)) {
    refuse("manifest-invalid", "identifiant");
  }
  const version = record.version;
  if (typeof version !== "string" || !/^\d{1,4}\.\d{1,4}\.\d{1,4}$/.test(version)) {
    refuse("manifest-invalid", "version");
  }
  const name = cleanText(record.name, NAME_MAX, true);
  const author = cleanText(record.author, NAME_MAX, true);
  const description = cleanText(record.description, DESCRIPTION_MAX, false);
  const kind = record.class;
  if (typeof kind !== "string") {
    refuse("manifest-invalid", "classe");
  }
  if (!(MOD_CLASSES as readonly string[]).includes(kind)) {
    refuse("class-unknown", kind.slice(0, 32));
  }
  const modClass = kind as ModClass;
  const permissions = record.permissions;
  if (!Array.isArray(permissions) || permissions.length > PERMISSIONS_MAX || permissions.some((entry) => typeof entry !== "string")) {
    refuse("manifest-invalid", "permissions");
  }
  const granted = permissions as string[];
  if (new Set(granted).size !== granted.length) {
    refuse("manifest-invalid", "permission en double");
  }
  for (const permission of granted) {
    if (!KNOWN_PERMISSIONS.includes(permission)) {
      refuse("permission-unknown", permission.slice(0, 32));
    }
  }
  if (modClass !== "plugin" && granted.length > 0) {
    refuse("permission-forbidden", granted[0]);
  }
  const files = record.files;
  if (!Array.isArray(files) || files.length === 0 || files.length >= ENTRIES_MAX) {
    refuse("manifest-invalid", "liste des fichiers");
  }
  const listed: ManifestFile[] = [];
  const seen = new Set<string>();
  for (const file of files) {
    if (typeof file !== "object" || file === null || Array.isArray(file)) {
      refuse("manifest-invalid", "fichier");
    }
    const entry = file as Record<string, unknown>;
    if (Object.keys(entry).some((key) => key !== "path" && key !== "sha256" && key !== "size")) {
      refuse("manifest-invalid", "clé de fichier inconnue");
    }
    const path = entry.path;
    const sha = entry.sha256;
    const size = entry.size;
    if (typeof path !== "string" || pathIssue(path) || path.toLowerCase() === "manifest.json") {
      refuse("path-invalid", typeof path === "string" ? path.slice(0, PATH_MAX_BYTES) : "chemin");
    }
    if (typeof sha !== "string" || !/^[0-9a-f]{64}$/.test(sha)) {
      refuse("manifest-invalid", "empreinte");
    }
    if (typeof size !== "number" || !Number.isInteger(size) || size < 0 || size > UNPACKED_MAX_BYTES) {
      refuse("manifest-invalid", "taille");
    }
    if (seen.has(path.toLowerCase())) {
      refuse("manifest-invalid", "fichier en double");
    }
    seen.add(path.toLowerCase());
    listed.push({ path, sha256: sha, size });
  }
  const sounds: Record<string, string> = Object.create(null) as Record<string, string>;
  if (record.sounds !== undefined) {
    if (typeof record.sounds !== "object" || record.sounds === null || Array.isArray(record.sounds)) {
      refuse("manifest-invalid", "sons");
    }
    const ordered = Object.entries(record.sounds as Record<string, unknown>).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    for (const [soundId, path] of ordered) {
      if (typeof path !== "string") {
        refuse("manifest-invalid", "chemin de son");
      }
      sounds[soundId] = path;
    }
  }
  let styles: string[] = [];
  if (record.styles !== undefined) {
    if (!Array.isArray(record.styles) || record.styles.length > STYLES_MAX || record.styles.some((entry) => typeof entry !== "string")) {
      refuse("manifest-invalid", "feuilles de style");
    }
    styles = record.styles as string[];
    if (new Set(styles).size !== styles.length) {
      refuse("manifest-invalid", "feuille de style en double");
    }
  }
  const preview = record.preview === undefined ? null : record.preview;
  const main = record.main === undefined ? null : record.main;
  if ((preview !== null && typeof preview !== "string") || (main !== null && typeof main !== "string")) {
    refuse("manifest-invalid", "aperçu ou script");
  }
  const soundCount = Object.keys(sounds).length;
  if (modClass === "theme" && (styles.length === 0 || soundCount > 0 || main !== null)) {
    refuse("manifest-invalid", "un thème déclare des feuilles de style et rien d'autre");
  }
  if (modClass === "soundpack" && (soundCount === 0 || styles.length > 0 || preview !== null || main !== null)) {
    refuse("manifest-invalid", "un pack de sons déclare des sons et rien d'autre");
  }
  if (modClass === "plugin" && (main === null || preview !== null)) {
    refuse("manifest-invalid", "un plugin déclare son script principal");
  }
  if (modClass === "plugin" && soundCount > 0 && !granted.includes("sounds:override")) {
    refuse("manifest-invalid", "des sons embarqués demandent la permission sounds:override");
  }
  if (modClass === "plugin" && styles.length > 0 && !granted.includes("theme:css")) {
    refuse("manifest-invalid", "des feuilles de style demandent la permission theme:css");
  }
  const known = new Set(listed.map((file) => file.path));
  const used = new Set<string>([...Object.values(sounds), ...styles]);
  for (const extra of [preview, main]) {
    if (extra !== null) {
      used.add(extra);
    }
  }
  for (const path of used) {
    if (!known.has(path)) {
      refuse("manifest-invalid", `fichier non déclaré ${path.slice(0, PATH_MAX_BYTES)}`);
    }
  }
  for (const path of known) {
    if (!used.has(path)) {
      refuse("manifest-invalid", `fichier inutilisé ${path.slice(0, PATH_MAX_BYTES)}`);
    }
  }
  return {
    format: MOD_FORMAT,
    id,
    name,
    version,
    author,
    description,
    class: modClass,
    permissions: [...granted],
    files: listed,
    sounds,
    styles: [...styles],
    preview,
    main,
  };
}

function readU32BE(bytes: Uint8Array, at: number): number {
  if (at < 0 || at + 4 > bytes.length) {
    refuse("audio-format", "lecture hors du fichier");
  }
  return ((bytes[at] << 24) | (bytes[at + 1] << 16) | (bytes[at + 2] << 8) | bytes[at + 3]) >>> 0;
}

function readU64BE(bytes: Uint8Array, at: number): number {
  return readU32BE(bytes, at) * 4294967296 + readU32BE(bytes, at + 4);
}

function probeWav(bytes: Uint8Array): AudioProbe {
  const riff = u32Audio(bytes, 4);
  if (riff + 8 !== bytes.length && riff + 9 !== bytes.length) {
    refuse("audio-format", "taille RIFF incohérente");
  }
  let at = 12;
  let byteRate = 0;
  let duration = -1;
  while (at + 8 <= bytes.length) {
    const id = ascii(bytes, at, 4);
    const size = u32Audio(bytes, at + 4);
    const body = at + 8;
    if (body + size > bytes.length) {
      refuse("audio-format", "morceau WAV hors du fichier");
    }
    if (id === "fmt ") {
      if (size < 16) {
        refuse("audio-format", "format WAV");
      }
      const format = bytes[body] | (bytes[body + 1] << 8);
      const channels = bytes[body + 2] | (bytes[body + 3] << 8);
      const rate = u32Audio(bytes, body + 4);
      byteRate = u32Audio(bytes, body + 8);
      const align = bytes[body + 12] | (bytes[body + 13] << 8);
      const bits = bytes[body + 14] | (bytes[body + 15] << 8);
      if (
        (format !== 1 && format !== 3 && format !== 0xfffe) ||
        channels < 1 ||
        channels > 8 ||
        rate < 8000 ||
        rate > 192000 ||
        ![8, 16, 24, 32].includes(bits) ||
        align !== (channels * bits) / 8 ||
        byteRate !== rate * align
      ) {
        refuse("audio-format", "format WAV");
      }
    } else if (id === "data") {
      if (byteRate === 0) {
        refuse("audio-format", "données WAV avant le format");
      }
      duration = size / byteRate;
    }
    at = body + size + (size % 2);
  }
  if (duration < 0) {
    refuse("audio-format", "données WAV absentes");
  }
  return { container: "wav", duration };
}

function u32Audio(bytes: Uint8Array, at: number): number {
  if (at < 0 || at + 4 > bytes.length) {
    refuse("audio-format", "lecture hors du fichier");
  }
  return (bytes[at] | (bytes[at + 1] << 8) | (bytes[at + 2] << 16) | (bytes[at + 3] << 24)) >>> 0;
}

function probeOgg(bytes: Uint8Array): AudioProbe {
  let at = 0;
  let serial = -1;
  let granule = 0;
  let codec: "opus" | "vorbis" | null = null;
  let preSkip = 0;
  let rate = 0;
  let pages = 0;
  while (at < bytes.length) {
    if (ascii(bytes, at, 4) !== "OggS" || bytes[at + 4] !== 0) {
      refuse("audio-format", "page Ogg illisible");
    }
    const type = bytes[at + 5];
    const low = u32Audio(bytes, at + 6);
    const high = u32Audio(bytes, at + 10);
    const pageSerial = u32Audio(bytes, at + 14);
    const segments = bytes[at + 26];
    if (segments === undefined || at + 27 + segments > bytes.length) {
      refuse("audio-format", "page Ogg tronquée");
    }
    let body = 0;
    for (let index = 0; index < segments; index += 1) {
      body += bytes[at + 27 + index];
    }
    const start = at + 27 + segments;
    if (start + body > bytes.length) {
      refuse("audio-format", "page Ogg tronquée");
    }
    if (pages === 0) {
      if ((type & 0x02) === 0) {
        refuse("audio-format", "début de flux Ogg absent");
      }
      serial = pageSerial;
      if (ascii(bytes, start, 8) === "OpusHead") {
        codec = "opus";
        preSkip = bytes[start + 10] | (bytes[start + 11] << 8);
      } else if (bytes[start] === 1 && ascii(bytes, start + 1, 6) === "vorbis") {
        codec = "vorbis";
        rate = u32Audio(bytes, start + 12);
      } else {
        refuse("audio-format", "codec Ogg non pris en charge");
      }
    } else if (pageSerial !== serial) {
      refuse("audio-format", "plusieurs flux Ogg");
    }
    if (!(low === 0xffffffff && high === 0xffffffff)) {
      granule = Math.max(granule, high * 4294967296 + low);
    }
    pages += 1;
    at = start + body;
  }
  if (codec === "opus") {
    return { container: "ogg-opus", duration: Math.max(0, granule - preSkip) / 48000 };
  }
  if (codec === "vorbis" && rate > 0) {
    return { container: "ogg-vorbis", duration: granule / rate };
  }
  return refuse("audio-format", "flux Ogg vide");
}

function vint(bytes: Uint8Array, at: number, keepMarker: boolean): { value: number; length: number; unknown: boolean } {
  const first = bytes[at];
  if (first === undefined || first === 0) {
    refuse("audio-format", "entier EBML illisible");
  }
  let length = 1;
  let mask = 0x80;
  while ((first & mask) === 0) {
    mask >>= 1;
    length += 1;
  }
  if (length > 8 || at + length > bytes.length) {
    refuse("audio-format", "entier EBML illisible");
  }
  let value = keepMarker ? first : first & (mask - 1);
  let ones = (first & (mask - 1)) === mask - 1;
  for (let index = 1; index < length; index += 1) {
    value = value * 256 + bytes[at + index];
    if (bytes[at + index] !== 0xff) {
      ones = false;
    }
  }
  return { value, length, unknown: !keepMarker && ones };
}

type Ebml = { id: number; start: number; end: number; unknown: boolean };

function element(bytes: Uint8Array, at: number, limit: number): Ebml {
  const id = vint(bytes, at, true);
  if (id.length > 4) {
    refuse("audio-format", "identifiant EBML");
  }
  const size = vint(bytes, at + id.length, false);
  const start = at + id.length + size.length;
  if (start > limit) {
    refuse("audio-format", "élément EBML hors du fichier");
  }
  const end = size.unknown ? limit : start + size.value;
  if (end > limit) {
    refuse("audio-format", "élément EBML hors du fichier");
  }
  return { id: id.value, start, end, unknown: size.unknown };
}

function ebmlUint(bytes: Uint8Array, item: Ebml): number {
  if (item.end - item.start > 8 || item.unknown) {
    refuse("audio-format", "entier EBML");
  }
  let value = 0;
  for (let index = item.start; index < item.end; index += 1) {
    value = value * 256 + bytes[index];
  }
  return value;
}

function ebmlFloat(bytes: Uint8Array, item: Ebml): number {
  const length = item.end - item.start;
  const view = new DataView(bytes.buffer, bytes.byteOffset + item.start, length);
  if (length === 4) {
    return view.getFloat32(0);
  }
  if (length === 8) {
    return view.getFloat64(0);
  }
  return refuse("audio-format", "durée EBML");
}

function probeWebm(bytes: Uint8Array): AudioProbe {
  const header = element(bytes, 0, bytes.length);
  if (header.id !== 0x1a45dfa3) {
    refuse("audio-format", "en-tête EBML");
  }
  let docType = "";
  for (let at = header.start; at < header.end; ) {
    const child = element(bytes, at, header.end);
    if (child.id === 0x4282) {
      docType = ascii(bytes, child.start, child.end - child.start).replace(/\0+$/, "");
    }
    at = child.end;
  }
  if (docType !== "webm") {
    refuse("audio-format", "type de document EBML");
  }
  const segment = element(bytes, header.end, bytes.length);
  if (segment.id !== 0x18538067) {
    refuse("audio-format", "segment WebM absent");
  }
  let scale = 1_000_000;
  let duration = -1;
  let audio = false;
  let video = false;
  for (let at = segment.start; at < segment.end; ) {
    const child = element(bytes, at, segment.end);
    if (child.id === 0x1f43b675) {
      break;
    }
    if (child.unknown) {
      refuse("audio-format", "élément WebM de taille inconnue");
    }
    if (child.id === 0x1549a966) {
      for (let inner = child.start; inner < child.end; ) {
        const item = element(bytes, inner, child.end);
        if (item.id === 0x2ad7b1) {
          scale = ebmlUint(bytes, item);
        } else if (item.id === 0x4489) {
          duration = ebmlFloat(bytes, item);
        }
        inner = item.end;
      }
    } else if (child.id === 0x1654ae6b) {
      for (let inner = child.start; inner < child.end; ) {
        const track = element(bytes, inner, child.end);
        if (track.id === 0xae) {
          for (let field = track.start; field < track.end; ) {
            const item = element(bytes, field, track.end);
            if (item.id === 0x83) {
              const type = ebmlUint(bytes, item);
              audio ||= type === 2;
              video ||= type === 1;
            }
            field = item.end;
          }
        }
        inner = track.end;
      }
    }
    at = child.end;
  }
  if (!audio || video) {
    refuse("audio-format", "piste audio WebM absente ou vidéo présente");
  }
  if (!(duration >= 0) || !Number.isFinite(duration) || scale <= 0) {
    refuse("audio-duration", "durée WebM non déclarée");
  }
  return { container: "webm", duration: (duration * scale) / 1e9 };
}

function boxes(bytes: Uint8Array, start: number, end: number): { type: string; start: number; end: number }[] {
  const out: { type: string; start: number; end: number }[] = [];
  let at = start;
  while (at < end) {
    if (at + 8 > end) {
      refuse("audio-format", "boîte MP4 tronquée");
    }
    let size = readU32BE(bytes, at);
    const type = ascii(bytes, at + 4, 4);
    let header = 8;
    if (size === 1) {
      size = readU64BE(bytes, at + 8);
      header = 16;
    } else if (size === 0) {
      size = end - at;
    }
    if (size < header || at + size > end) {
      refuse("audio-format", "boîte MP4 hors du fichier");
    }
    out.push({ type, start: at + header, end: at + size });
    at += size;
  }
  return out;
}

function probeMp4(bytes: Uint8Array): AudioProbe {
  const top = boxes(bytes, 0, bytes.length);
  if (top[0]?.type !== "ftyp") {
    refuse("audio-format", "boîte ftyp absente");
  }
  const moov = top.find((box) => box.type === "moov");
  if (moov === undefined) {
    refuse("audio-format", "boîte moov absente");
  }
  let duration = -1;
  let audio = false;
  let video = false;
  for (const box of boxes(bytes, moov.start, moov.end)) {
    if (box.type === "mvhd") {
      const version = bytes[box.start];
      const scale = version === 1 ? readU32BE(bytes, box.start + 20) : readU32BE(bytes, box.start + 12);
      const length = version === 1 ? readU64BE(bytes, box.start + 24) : readU32BE(bytes, box.start + 16);
      if (scale === 0) {
        refuse("audio-format", "échelle de temps MP4");
      }
      duration = length / scale;
    } else if (box.type === "trak") {
      for (const media of boxes(bytes, box.start, box.end)) {
        if (media.type !== "mdia") {
          continue;
        }
        for (const part of boxes(bytes, media.start, media.end)) {
          if (part.type === "hdlr") {
            const handler = ascii(bytes, part.start + 8, 4);
            audio ||= handler === "soun";
            video ||= handler === "vide";
          }
        }
      }
    }
  }
  if (duration < 0) {
    refuse("audio-format", "boîte mvhd absente");
  }
  if (!audio || video) {
    refuse("audio-format", "piste audio MP4 absente ou vidéo présente");
  }
  return { container: "mp4", duration };
}

const MP3_RATES: readonly (readonly number[])[] = [
  [11025, 12000, 8000],
  [],
  [22050, 24000, 16000],
  [44100, 48000, 32000],
];
const MP3_BITRATES_V1 = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
const MP3_BITRATES_V2 = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

function probeMp3(bytes: Uint8Array): AudioProbe {
  let at = 0;
  if (ascii(bytes, 0, 3) === "ID3") {
    if (bytes.length < 10 || [6, 7, 8, 9].some((index) => (bytes[index] & 0x80) !== 0)) {
      refuse("audio-format", "étiquette ID3");
    }
    const size = (bytes[6] << 21) | (bytes[7] << 14) | (bytes[8] << 7) | bytes[9];
    at = 10 + size + ((bytes[5] & 0x10) !== 0 ? 10 : 0);
  }
  let end = bytes.length;
  if (end - 128 >= at && ascii(bytes, end - 128, 3) === "TAG") {
    end -= 128;
  }
  let frames = 0;
  let duration = 0;
  while (at < end) {
    if (at + 4 > end || bytes[at] !== 0xff || (bytes[at + 1] & 0xe0) !== 0xe0) {
      refuse("audio-format", "trame MP3 illisible");
    }
    const version = (bytes[at + 1] >> 3) & 3;
    const layer = (bytes[at + 1] >> 1) & 3;
    const bitrateIndex = bytes[at + 2] >> 4;
    const rateIndex = (bytes[at + 2] >> 2) & 3;
    const padding = (bytes[at + 2] >> 1) & 1;
    if (version === 1 || layer !== 1 || bitrateIndex === 0 || bitrateIndex === 15 || rateIndex === 3) {
      refuse("audio-format", "trame MP3 illisible");
    }
    const rate = MP3_RATES[version][rateIndex];
    const bitrate = (version === 3 ? MP3_BITRATES_V1 : MP3_BITRATES_V2)[bitrateIndex] * 1000;
    const length = Math.floor(((version === 3 ? 144 : 72) * bitrate) / rate) + padding;
    if (at + length > end) {
      refuse("audio-format", "trame MP3 tronquée");
    }
    duration += (version === 3 ? 1152 : 576) / rate;
    frames += 1;
    at += length;
  }
  if (frames === 0) {
    refuse("audio-format", "aucune trame MP3");
  }
  return { container: "mp3", duration };
}

export function probeAudio(bytes: Uint8Array): AudioProbe {
  if (ascii(bytes, 0, 4) === "RIFF" && ascii(bytes, 8, 4) === "WAVE") {
    return probeWav(bytes);
  }
  if (ascii(bytes, 0, 4) === "OggS") {
    return probeOgg(bytes);
  }
  if (startsWith(bytes, [0x1a, 0x45, 0xdf, 0xa3])) {
    return probeWebm(bytes);
  }
  if (ascii(bytes, 4, 4) === "ftyp") {
    return probeMp4(bytes);
  }
  if (ascii(bytes, 0, 3) === "ID3" || (bytes[0] === 0xff && (bytes[1] & 0xe0) === 0xe0)) {
    return probeMp3(bytes);
  }
  return refuse("audio-format", "contenu non audio");
}

export function sniffImage(bytes: Uint8Array): string | null {
  if (startsWith(bytes, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) {
    return "image/png";
  }
  if (startsWith(bytes, [0xff, 0xd8, 0xff])) {
    return "image/jpeg";
  }
  if (ascii(bytes, 0, 4) === "RIFF" && ascii(bytes, 8, 4) === "WEBP") {
    return "image/webp";
  }
  return null;
}

function utf8(bytes: Uint8Array): string {
  try {
    const text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
    return text.startsWith("\uFEFF") ? text.slice(1) : text;
  } catch {
    return refuse("text-encoding", "texte non UTF-8");
  }
}

export function soundLimits(ids: readonly string[]): { bytes: number; seconds: number } {
  const ring = ids.length > 0 && ids.every((id) => id === RING_SOUND_ID);
  return ring ? { bytes: RING_MAX_BYTES, seconds: RING_MAX_SECONDS } : { bytes: SOUND_MAX_BYTES, seconds: SOUND_MAX_SECONDS };
}

export function checkSound(bytes: Uint8Array, ids: readonly string[], label: string): AudioProbe {
  const limits = soundLimits(ids);
  if (looksLikeArchive(bytes)) {
    refuse("nested-archive", label);
  }
  if (bytes.length > limits.bytes) {
    refuse("file-size", label);
  }
  const probe = probeAudio(bytes);
  if (!(probe.duration > 0) || !Number.isFinite(probe.duration)) {
    refuse("audio-format", label);
  }
  if (probe.duration > limits.seconds) {
    refuse("audio-duration", label);
  }
  return probe;
}

export function soundVerdict(
  bytes: Uint8Array,
  ids: readonly string[],
  label: string,
): { ok: true; probe: AudioProbe } | { ok: false; code: ModErrorCode; detail: string } {
  try {
    return { ok: true, probe: checkSound(bytes, ids, label) };
  } catch (caught) {
    if (caught instanceof Refusal) {
      return { ok: false, code: caught.code, detail: caught.detail };
    }
    return { ok: false, code: "audio-format", detail: label };
  }
}

export function soundExtension(container: AudioContainer): string {
  return container === "ogg-opus" || container === "ogg-vorbis" ? "ogg" : container === "mp4" ? "m4a" : container;
}

export function cssCode(kinds: readonly string[]): ModErrorCode | null {
  const first = kinds[0];
  return first === undefined ? null : (CSS_CODES[first] ?? "css-syntax");
}

async function verifyOrThrow(bytes: Uint8Array, deps: VerifyDeps): Promise<VerifiedMod> {
  const entries = readEntries(bytes);
  const files = entries.filter((entry) => !entry.directory);
  const manifestEntry = files.find((entry) => entry.name === "manifest.json");
  if (manifestEntry === undefined) {
    refuse("manifest-missing", "manifest.json");
  }
  if (manifestEntry.size > MANIFEST_MAX_BYTES) {
    refuse("file-size", "manifest.json");
  }
  const manifest = parseManifest(utf8(await contentOf(bytes, manifestEntry)));
  const byPath = new Map(files.map((entry) => [entry.name, entry]));
  const listed = new Set(manifest.files.map((file) => file.path));
  for (const entry of files) {
    if (entry.name !== "manifest.json" && !listed.has(entry.name)) {
      refuse("file-unlisted", entry.name);
    }
  }
  const contents = new Map<string, Uint8Array>();
  for (const file of manifest.files) {
    const entry = byPath.get(file.path);
    if (entry === undefined) {
      refuse("file-missing", file.path);
    }
    const data = await contentOf(bytes, entry);
    if (data.length !== file.size || (await sha256Hex(data)) !== file.sha256) {
      refuse("hash-mismatch", file.path);
    }
    contents.set(file.path, data);
  }
  for (const [path, data] of contents) {
    if (looksLikeArchive(data)) {
      refuse("nested-archive", path);
    }
  }
  const soundPaths = new Map<string, string[]>();
  for (const [soundId, path] of Object.entries(manifest.sounds)) {
    if (!deps.soundIds.has(soundId)) {
      refuse("sound-unknown", soundId.slice(0, 64));
    }
    soundPaths.set(path, [...(soundPaths.get(path) ?? []), soundId]);
  }
  const sounds: VerifiedSound[] = [];
  const probes = new Map<string, AudioProbe>();
  for (const [path, ids] of soundPaths) {
    if (!SOUND_EXTENSIONS.includes(extensionOf(path))) {
      refuse("type-forbidden", path);
    }
    probes.set(path, checkSound(contents.get(path) ?? new Uint8Array(), ids, path));
  }
  for (const [soundId, path] of Object.entries(manifest.sounds)) {
    const probe = probes.get(path);
    const data = contents.get(path);
    if (probe !== undefined && data !== undefined) {
      sounds.push({ id: soundId, path, container: probe.container, duration: probe.duration, bytes: data });
    }
  }
  const styles: { path: string; css: string }[] = [];
  for (const path of manifest.styles) {
    if (extensionOf(path) !== "css") {
      refuse("type-forbidden", path);
    }
    const data = contents.get(path) ?? new Uint8Array();
    if (data.length > CODE_MAX_BYTES) {
      refuse("file-size", path);
    }
    const css = utf8(data);
    const code = cssCode(deps.css(css));
    if (code !== null) {
      refuse(code, path);
    }
    styles.push({ path, css });
  }
  let preview: VerifiedMod["preview"] = null;
  if (manifest.preview !== null) {
    if (!PREVIEW_EXTENSIONS.includes(extensionOf(manifest.preview))) {
      refuse("type-forbidden", manifest.preview);
    }
    const data = contents.get(manifest.preview) ?? new Uint8Array();
    if (data.length > PREVIEW_MAX_BYTES) {
      refuse("file-size", manifest.preview);
    }
    const type = sniffImage(data);
    if (type === null) {
      refuse("image-format", manifest.preview);
    }
    preview = { path: manifest.preview, type, bytes: data };
  }
  let code: string | null = null;
  if (manifest.main !== null) {
    if (extensionOf(manifest.main) !== "js") {
      refuse("type-forbidden", manifest.main);
    }
    const data = contents.get(manifest.main) ?? new Uint8Array();
    if (data.length > CODE_MAX_BYTES) {
      refuse("file-size", manifest.main);
    }
    code = utf8(data);
  }
  const unpacked = files.reduce((sum, entry) => sum + entry.size, 0);
  return { manifest, sha256: await sha256Hex(bytes), bytes: bytes.length, unpacked, sounds, styles, preview, code };
}

export async function verifyArchive(bytes: Uint8Array, deps: VerifyDeps): Promise<ModVerdict> {
  try {
    return { ok: true, mod: await verifyOrThrow(bytes, deps) };
  } catch (caught) {
    if (caught instanceof Refusal) {
      return { ok: false, code: caught.code, detail: caught.detail };
    }
    return { ok: false, code: "zip-invalid", detail: "archive illisible" };
  }
}

async function deflateRaw(input: Uint8Array): Promise<Uint8Array> {
  const stream = new Blob([input as Uint8Array<ArrayBuffer>]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

function put16(out: number[], value: number): void {
  out.push(value & 0xff, (value >>> 8) & 0xff);
}

function put32(out: number[], value: number): void {
  out.push(value & 0xff, (value >>> 8) & 0xff, (value >>> 16) & 0xff, (value >>> 24) & 0xff);
}

export async function writeArchive(files: readonly ArchiveFile[]): Promise<Uint8Array> {
  const encoder = new TextEncoder();
  const parts: Uint8Array[] = [];
  const central: number[] = [];
  let offset = 0;
  for (const file of files) {
    const name = encoder.encode(file.path);
    const packed = file.compress ? await deflateRaw(file.bytes) : file.bytes;
    const deflated = file.compress && packed.length < file.bytes.length;
    const body = deflated ? packed : file.bytes;
    const method = deflated ? 8 : 0;
    const crc = crc32(file.bytes);
    const local: number[] = [];
    put32(local, 0x04034b50);
    put16(local, 20);
    put16(local, 0x0800);
    put16(local, method);
    put16(local, 0);
    put16(local, 0x21);
    put32(local, crc);
    put32(local, body.length);
    put32(local, file.bytes.length);
    put16(local, name.length);
    put16(local, 0);
    parts.push(new Uint8Array(local), name, body);
    put32(central, 0x02014b50);
    put16(central, 20);
    put16(central, 20);
    put16(central, 0x0800);
    put16(central, method);
    put16(central, 0);
    put16(central, 0x21);
    put32(central, crc);
    put32(central, body.length);
    put32(central, file.bytes.length);
    put16(central, name.length);
    put16(central, 0);
    put16(central, 0);
    put16(central, 0);
    put16(central, 0);
    put32(central, 0);
    put32(central, offset);
    central.push(...name);
    offset += local.length + name.length + body.length;
  }
  const end: number[] = [];
  put32(end, 0x06054b50);
  put16(end, 0);
  put16(end, 0);
  put16(end, files.length);
  put16(end, files.length);
  put32(end, central.length);
  put32(end, offset);
  put16(end, 0);
  parts.push(new Uint8Array(central), new Uint8Array(end));
  const total = parts.reduce((sum, part) => sum + part.length, 0);
  const out = new Uint8Array(total);
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

export type ModDraft = {
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  class: ModClass;
  sounds?: Record<string, string>;
  styles?: string[];
  preview?: string | null;
  permissions?: string[];
  main?: string;
};

export async function buildArchive(draft: ModDraft, files: readonly { path: string; bytes: Uint8Array }[]): Promise<Uint8Array> {
  const listed: ManifestFile[] = [];
  for (const file of files) {
    listed.push({ path: file.path, sha256: await sha256Hex(file.bytes), size: file.bytes.length });
  }
  const manifest: Record<string, unknown> = {
    format: MOD_FORMAT,
    id: draft.id,
    name: draft.name,
    version: draft.version,
    author: draft.author,
    description: draft.description,
    class: draft.class,
    permissions: draft.permissions ?? [],
    files: listed,
  };
  if (draft.main !== undefined) {
    manifest.main = draft.main;
  }
  if (draft.sounds !== undefined) {
    manifest.sounds = draft.sounds;
  }
  if (draft.styles !== undefined) {
    manifest.styles = draft.styles;
  }
  if (draft.preview !== undefined && draft.preview !== null) {
    manifest.preview = draft.preview;
  }
  const text = new TextEncoder().encode(`${JSON.stringify(manifest, null, 2)}\n`);
  return writeArchive([
    { path: "manifest.json", bytes: text, compress: true },
    ...files.map((file) => ({ path: file.path, bytes: file.bytes, compress: extensionOf(file.path) === "css" })),
  ]);
}

export function modSlug(name: string): string {
  const slug = name
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40)
    .replace(/-+$/g, "");
  return slug.length >= 3 ? slug : `mod-${slug === "" ? "local" : slug}`;
}

export function modFileName(name: string): string {
  return `${modSlug(name)}${MOD_EXTENSION}`;
}

export const MOD_ERROR_TEXT: Readonly<Record<ModErrorCode, string>> = {
  "archive-size": "L'archive dépasse 16 Mo.",
  "zip-invalid": "L'archive est endommagée ou n'est pas une archive .rcordmod valide.",
  "zip-unsupported": "Archive refusée : chiffrement, ZIP64, plusieurs volumes ou méthode de compression non prise en charge.",
  "entry-count": "L'archive contient plus de 100 entrées.",
  "path-invalid": "Un chemin de fichier est refusé (« .. », chemin absolu, barre oblique inverse ou caractère interdit).",
  symlink: "L'archive contient un lien symbolique.",
  "nested-archive": "L'archive contient une autre archive.",
  "duplicate-entry": "L'archive contient deux fois le même fichier.",
  ratio: "Taux de compression suspect (plus de 20 pour 1) : archive refusée.",
  "unpacked-size": "Le contenu décompressé dépasse 15 Mo.",
  "manifest-missing": "manifest.json est absent.",
  "manifest-invalid": "manifest.json est invalide.",
  "class-unknown": "Classe de mod inconnue (thème, pack de sons ou plugin attendu).",
  "permission-unknown": "Le mod demande une permission inconnue.",
  "permission-forbidden": "Un thème ou un pack de sons ne peut demander aucune permission.",
  "file-unlisted": "L'archive contient un fichier absent de manifest.json.",
  "file-missing": "Un fichier déclaré dans manifest.json est absent.",
  "hash-mismatch": "L'empreinte SHA-256 d'un fichier ne correspond pas à manifest.json.",
  "file-size": "Un fichier dépasse sa taille maximale (1 Mo par son, 2 Mo pour la sonnerie, 256 Ko par feuille CSS ou script).",
  "type-forbidden": "Type de fichier interdit à cet endroit.",
  "sound-unknown": "Le pack remplace un son inconnu de rcord.",
  "audio-format": "Un son n'est pas un fichier audio Ogg, WebM, MP4/M4A, MP3 ou WAV valide.",
  "audio-duration": "Un son dépasse sa durée maximale (10 s, 15 s pour la sonnerie) ou ne déclare pas sa durée.",
  "image-format": "L'aperçu n'est pas une image PNG, JPEG ou WebP.",
  "text-encoding": "Un fichier texte n'est pas en UTF-8.",
  "css-import": "Une feuille CSS utilise @import.",
  "css-url": "Une feuille CSS charge une ressource externe.",
  "css-script": "Une feuille CSS contient javascript: ou vbscript:.",
  "css-forbidden": "Une feuille CSS utilise expression(), behavior ou -moz-binding.",
  "css-sensitive": "Une feuille CSS vise un champ sensible (mot de passe, jeton, code).",
  "css-protected": "Une feuille CSS vise une zone protégée de rcord ou sa plage de z-index réservée.",
  "css-at-rule": "Une feuille CSS utilise une règle @ non autorisée.",
  "css-syntax": "Une feuille CSS est mal formée.",
};
