export type QrLevel = "L" | "M" | "Q" | "H";

export type QrOptions = { level?: QrLevel; mask?: number };

export type QrCode = {
  version: number;
  level: QrLevel;
  mask: number;
  size: number;
  modules: boolean[][];
};

export type QrPath = { size: number; viewBox: string; d: string };

export const QR_MIN_VERSION = 1;
export const QR_MAX_VERSION = 22;
export const QR_QUIET_ZONE = 4;

const LEVEL_INDEX: Readonly<Record<QrLevel, number>> = { L: 0, M: 1, Q: 2, H: 3 };
const LEVEL_FORMAT_BITS: Readonly<Record<QrLevel, number>> = { L: 1, M: 0, Q: 3, H: 2 };

const EC_CODEWORDS_PER_BLOCK: readonly (readonly number[])[] = [
  [7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28],
  [10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28],
  [13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30],
  [17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24],
];

const EC_BLOCK_COUNT: readonly (readonly number[])[] = [
  [1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9],
  [1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17],
  [1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23],
  [1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34],
];

const MODE_BYTE = 0b0100;
const PAD_BYTES = [0xec, 0x11] as const;
const FIELD_POLYNOMIAL = 0x11d;
const FORMAT_GENERATOR = 0x537;
const FORMAT_XOR = 0x5412;
const VERSION_GENERATOR = 0x1f25;
const PENALTY_RUN = 3;
const PENALTY_BLOCK = 3;
const PENALTY_FINDER = 40;
const PENALTY_BALANCE = 10;

type Grid = { size: number; modules: boolean[][]; reserved: boolean[][] };

type Field = { exp: Uint8Array; log: Uint8Array };

function buildField(): Field {
  const exp = new Uint8Array(512);
  const log = new Uint8Array(256);
  let value = 1;
  for (let power = 0; power < 255; power++) {
    exp[power] = value;
    log[value] = power;
    value <<= 1;
    if (value & 0x100) {
      value ^= FIELD_POLYNOMIAL;
    }
  }
  for (let power = 255; power < exp.length; power++) {
    exp[power] = exp[power - 255];
  }
  return { exp, log };
}

const FIELD = buildField();

function multiply(left: number, right: number): number {
  if (left === 0 || right === 0) {
    return 0;
  }
  return FIELD.exp[FIELD.log[left] + FIELD.log[right]];
}

function generatorPolynomial(degree: number): number[] {
  const coefficients = new Array<number>(degree).fill(0);
  coefficients[degree - 1] = 1;
  let root = 1;
  for (let step = 0; step < degree; step++) {
    for (let index = 0; index < degree; index++) {
      coefficients[index] = multiply(coefficients[index], root);
      if (index + 1 < degree) {
        coefficients[index] ^= coefficients[index + 1];
      }
    }
    root = multiply(root, 2);
  }
  return coefficients;
}

function errorCorrection(data: readonly number[], generator: readonly number[]): number[] {
  const degree = generator.length;
  const result = new Array<number>(degree).fill(0);
  for (const byte of data) {
    const factor = byte ^ result[0];
    for (let index = 0; index < degree - 1; index++) {
      result[index] = result[index + 1] ^ multiply(generator[index], factor);
    }
    result[degree - 1] = multiply(generator[degree - 1], factor);
  }
  return result;
}

function checkVersion(version: number): void {
  if (!Number.isInteger(version) || version < QR_MIN_VERSION || version > QR_MAX_VERSION) {
    throw new RangeError(`Version QR invalide : ${version}`);
  }
}

function rawDataModules(version: number): number {
  let modules = (16 * version + 128) * version + 64;
  if (version >= 2) {
    const alignments = Math.floor(version / 7) + 2;
    modules -= (25 * alignments - 10) * alignments - 55;
    if (version >= 7) {
      modules -= 36;
    }
  }
  return modules;
}

function blockLayout(version: number, level: QrLevel): { blocks: number; ecLength: number } {
  const index = LEVEL_INDEX[level];
  return {
    blocks: EC_BLOCK_COUNT[index][version - 1],
    ecLength: EC_CODEWORDS_PER_BLOCK[index][version - 1],
  };
}

function dataCodewordCount(version: number, level: QrLevel): number {
  const { blocks, ecLength } = blockLayout(version, level);
  return Math.floor(rawDataModules(version) / 8) - blocks * ecLength;
}

function countBits(version: number): number {
  return version < 10 ? 8 : 16;
}

export function qrCapacity(version: number, level: QrLevel = "M"): number {
  checkVersion(version);
  return Math.floor((dataCodewordCount(version, level) * 8 - 4 - countBits(version)) / 8);
}

function appendBits(bits: number[], value: number, length: number): void {
  for (let shift = length - 1; shift >= 0; shift--) {
    bits.push((value >>> shift) & 1);
  }
}

function dataCodewords(bytes: Uint8Array, version: number, level: QrLevel): number[] {
  const capacity = dataCodewordCount(version, level);
  const capacityBits = capacity * 8;
  const bits: number[] = [];
  appendBits(bits, MODE_BYTE, 4);
  appendBits(bits, bytes.length, countBits(version));
  for (const byte of bytes) {
    appendBits(bits, byte, 8);
  }
  appendBits(bits, 0, Math.min(4, capacityBits - bits.length));
  appendBits(bits, 0, (8 - (bits.length % 8)) % 8);
  const codewords: number[] = [];
  for (let offset = 0; offset < bits.length; offset += 8) {
    let value = 0;
    for (let bit = 0; bit < 8; bit++) {
      value = (value << 1) | bits[offset + bit];
    }
    codewords.push(value);
  }
  for (let pad = 0; codewords.length < capacity; pad++) {
    codewords.push(PAD_BYTES[pad % PAD_BYTES.length]);
  }
  return codewords;
}

function interleave(data: readonly number[], version: number, level: QrLevel): number[] {
  const { blocks, ecLength } = blockLayout(version, level);
  const rawCodewords = Math.floor(rawDataModules(version) / 8);
  const shortBlocks = blocks - (rawCodewords % blocks);
  const shortDataLength = Math.floor(rawCodewords / blocks) - ecLength;
  const generator = generatorPolynomial(ecLength);
  const dataBlocks: number[][] = [];
  const ecBlocks: number[][] = [];
  let offset = 0;
  for (let block = 0; block < blocks; block++) {
    const length = shortDataLength + (block < shortBlocks ? 0 : 1);
    const slice = data.slice(offset, offset + length);
    offset += length;
    dataBlocks.push(slice);
    ecBlocks.push(errorCorrection(slice, generator));
  }
  const result: number[] = [];
  for (let index = 0; index <= shortDataLength; index++) {
    for (const block of dataBlocks) {
      if (index < block.length) {
        result.push(block[index]);
      }
    }
  }
  for (let index = 0; index < ecLength; index++) {
    for (const block of ecBlocks) {
      result.push(block[index]);
    }
  }
  return result;
}

function createGrid(version: number): Grid {
  const size = version * 4 + 17;
  const row = (): boolean[] => new Array<boolean>(size).fill(false);
  return {
    size,
    modules: Array.from({ length: size }, row),
    reserved: Array.from({ length: size }, row),
  };
}

function setFunction(grid: Grid, x: number, y: number, dark: boolean): void {
  grid.modules[y][x] = dark;
  grid.reserved[y][x] = true;
}

function drawFinder(grid: Grid, centerX: number, centerY: number): void {
  for (let dy = -4; dy <= 4; dy++) {
    for (let dx = -4; dx <= 4; dx++) {
      const x = centerX + dx;
      const y = centerY + dy;
      if (x >= 0 && x < grid.size && y >= 0 && y < grid.size) {
        const distance = Math.max(Math.abs(dx), Math.abs(dy));
        setFunction(grid, x, y, distance !== 2 && distance !== 4);
      }
    }
  }
}

function drawAlignment(grid: Grid, centerX: number, centerY: number): void {
  for (let dy = -2; dy <= 2; dy++) {
    for (let dx = -2; dx <= 2; dx++) {
      setFunction(grid, centerX + dx, centerY + dy, Math.max(Math.abs(dx), Math.abs(dy)) !== 1);
    }
  }
}

function alignmentPositions(version: number, size: number): number[] {
  if (version === 1) {
    return [];
  }
  const count = Math.floor(version / 7) + 2;
  const step = Math.ceil((version * 4 + 4) / (count * 2 - 2)) * 2;
  const positions = [6];
  for (let position = size - 7; positions.length < count; position -= step) {
    positions.splice(1, 0, position);
  }
  return positions;
}

function formatBits(level: QrLevel, mask: number): number {
  const data = (LEVEL_FORMAT_BITS[level] << 3) | mask;
  let remainder = data;
  for (let step = 0; step < 10; step++) {
    remainder = (remainder << 1) ^ ((remainder >>> 9) * FORMAT_GENERATOR);
  }
  return ((data << 10) | remainder) ^ FORMAT_XOR;
}

function drawFormat(grid: Grid, level: QrLevel, mask: number): void {
  const bits = formatBits(level, mask);
  const bit = (index: number): boolean => ((bits >>> index) & 1) !== 0;
  const last = grid.size - 1;
  for (let index = 0; index <= 5; index++) {
    setFunction(grid, 8, index, bit(index));
  }
  setFunction(grid, 8, 7, bit(6));
  setFunction(grid, 8, 8, bit(7));
  setFunction(grid, 7, 8, bit(8));
  for (let index = 9; index < 15; index++) {
    setFunction(grid, 14 - index, 8, bit(index));
  }
  for (let index = 0; index < 8; index++) {
    setFunction(grid, last - index, 8, bit(index));
  }
  for (let index = 8; index < 15; index++) {
    setFunction(grid, 8, grid.size - 15 + index, bit(index));
  }
  setFunction(grid, 8, grid.size - 8, true);
}

function drawVersion(grid: Grid, version: number): void {
  if (version < 7) {
    return;
  }
  let remainder = version;
  for (let step = 0; step < 12; step++) {
    remainder = (remainder << 1) ^ ((remainder >>> 11) * VERSION_GENERATOR);
  }
  const bits = (version << 12) | remainder;
  for (let index = 0; index < 18; index++) {
    const dark = ((bits >>> index) & 1) !== 0;
    const along = grid.size - 11 + (index % 3);
    const across = Math.floor(index / 3);
    setFunction(grid, along, across, dark);
    setFunction(grid, across, along, dark);
  }
}

function drawFunctionPatterns(grid: Grid, version: number, level: QrLevel): void {
  const { size } = grid;
  for (let index = 0; index < size; index++) {
    setFunction(grid, 6, index, index % 2 === 0);
    setFunction(grid, index, 6, index % 2 === 0);
  }
  drawFinder(grid, 3, 3);
  drawFinder(grid, size - 4, 3);
  drawFinder(grid, 3, size - 4);
  const positions = alignmentPositions(version, size);
  const last = positions.length - 1;
  for (let row = 0; row <= last; row++) {
    for (let column = 0; column <= last; column++) {
      const corner =
        (row === 0 && column === 0) || (row === 0 && column === last) || (row === last && column === 0);
      if (!corner) {
        drawAlignment(grid, positions[column], positions[row]);
      }
    }
  }
  drawFormat(grid, level, 0);
  drawVersion(grid, version);
}

function drawCodewords(grid: Grid, codewords: readonly number[]): void {
  const { size } = grid;
  const total = codewords.length * 8;
  let index = 0;
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) {
      right = 5;
    }
    const upward = ((right + 1) & 2) === 0;
    for (let vertical = 0; vertical < size; vertical++) {
      const y = upward ? size - 1 - vertical : vertical;
      for (let offset = 0; offset < 2; offset++) {
        const x = right - offset;
        if (!grid.reserved[y][x] && index < total) {
          grid.modules[y][x] = ((codewords[index >>> 3] >>> (7 - (index & 7))) & 1) !== 0;
          index += 1;
        }
      }
    }
  }
}

function maskApplies(mask: number, x: number, y: number): boolean {
  switch (mask) {
    case 0:
      return (x + y) % 2 === 0;
    case 1:
      return y % 2 === 0;
    case 2:
      return x % 3 === 0;
    case 3:
      return (x + y) % 3 === 0;
    case 4:
      return (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0;
    case 5:
      return ((x * y) % 2) + ((x * y) % 3) === 0;
    case 6:
      return (((x * y) % 2) + ((x * y) % 3)) % 2 === 0;
    default:
      return (((x + y) % 2) + ((x * y) % 3)) % 2 === 0;
  }
}

function applyMask(grid: Grid, mask: number): void {
  for (let y = 0; y < grid.size; y++) {
    for (let x = 0; x < grid.size; x++) {
      if (!grid.reserved[y][x] && maskApplies(mask, x, y)) {
        grid.modules[y][x] = !grid.modules[y][x];
      }
    }
  }
}

function lightBetween(line: readonly boolean[], from: number, to: number): boolean {
  for (let index = Math.max(from, 0); index < Math.min(to, line.length); index++) {
    if (line[index]) {
      return false;
    }
  }
  return true;
}

function linePenalty(line: readonly boolean[]): number {
  let score = 0;
  let run = 1;
  for (let index = 1; index <= line.length; index++) {
    if (index < line.length && line[index] === line[index - 1]) {
      run += 1;
    } else {
      if (run >= 5) {
        score += PENALTY_RUN + run - 5;
      }
      run = 1;
    }
  }
  for (let index = 0; index + 7 <= line.length; index++) {
    const finderLike =
      line[index] &&
      !line[index + 1] &&
      line[index + 2] &&
      line[index + 3] &&
      line[index + 4] &&
      !line[index + 5] &&
      line[index + 6];
    if (finderLike && (lightBetween(line, index - 4, index) || lightBetween(line, index + 7, index + 11))) {
      score += PENALTY_FINDER;
    }
  }
  return score;
}

function penalty(modules: readonly (readonly boolean[])[]): number {
  const size = modules.length;
  let score = 0;
  let dark = 0;
  for (let index = 0; index < size; index++) {
    score += linePenalty(modules[index]);
    score += linePenalty(modules.map((row) => row[index]));
  }
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const color = modules[y][x];
      if (color) {
        dark += 1;
      }
      if (
        x + 1 < size &&
        y + 1 < size &&
        color === modules[y][x + 1] &&
        color === modules[y + 1][x] &&
        color === modules[y + 1][x + 1]
      ) {
        score += PENALTY_BLOCK;
      }
    }
  }
  const total = size * size;
  score += Math.floor((Math.abs(dark * 2 - total) * 10) / total) * PENALTY_BALANCE;
  return score;
}

function chooseMask(grid: Grid, level: QrLevel): number {
  let best = 0;
  let bestScore = Number.POSITIVE_INFINITY;
  for (let mask = 0; mask < 8; mask++) {
    applyMask(grid, mask);
    drawFormat(grid, level, mask);
    const score = penalty(grid.modules);
    if (score < bestScore) {
      best = mask;
      bestScore = score;
    }
    applyMask(grid, mask);
  }
  return best;
}

export function encodeQr(text: string, options: QrOptions = {}): QrCode {
  const level = options.level ?? "M";
  const forced = options.mask;
  if (forced !== undefined && (!Number.isInteger(forced) || forced < 0 || forced > 7)) {
    throw new RangeError(`Masque QR invalide : ${forced}`);
  }
  const bytes = new TextEncoder().encode(text);
  let version = QR_MIN_VERSION;
  while (bytes.length > qrCapacity(version, level)) {
    if (version === QR_MAX_VERSION) {
      throw new RangeError("Texte trop long pour un QR code");
    }
    version += 1;
  }
  const grid = createGrid(version);
  drawFunctionPatterns(grid, version, level);
  drawCodewords(grid, interleave(dataCodewords(bytes, version, level), version, level));
  const mask = forced ?? chooseMask(grid, level);
  applyMask(grid, mask);
  drawFormat(grid, level, mask);
  return { version, level, mask, size: grid.size, modules: grid.modules };
}

export function qrMatrix(text: string, level: QrLevel = "M"): boolean[][] {
  return encodeQr(text, { level }).modules;
}

export function qrPath(
  modules: readonly (readonly boolean[])[],
  quietZone: number = QR_QUIET_ZONE,
): QrPath {
  if (!Number.isInteger(quietZone) || quietZone < 0) {
    throw new RangeError(`Zone de silence invalide : ${quietZone}`);
  }
  const size = modules.length + quietZone * 2;
  const parts: string[] = [];
  modules.forEach((row, y) => {
    let x = 0;
    while (x < row.length) {
      if (!row[x]) {
        x += 1;
        continue;
      }
      let end = x;
      while (end < row.length && row[end]) {
        end += 1;
      }
      const width = end - x;
      parts.push(`M${x + quietZone} ${y + quietZone}h${width}v1h-${width}z`);
      x = end;
    }
  });
  return { size, viewBox: `0 0 ${size} ${size}`, d: parts.join("") };
}
