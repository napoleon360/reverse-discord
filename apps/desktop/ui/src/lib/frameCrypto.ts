export type MediaKind = "voice" | "screen-audio" | "camera" | "screen";

export type FrameCodec = "opus" | "vp8" | "vp9" | "h264";

export type ClearRange = { at: number; length: number };

export type FramePlan = { plain: Uint8Array; ranges: ClearRange[]; units: ClearRange[] | null };

export type Trailer = {
  size: number;
  counter: number;
  epoch: number;
  leaf: number;
  ranges: ClearRange[];
  tag: Uint8Array;
  covered: Uint8Array;
};

export type SealInput = {
  key: CryptoKey;
  kind: MediaKind;
  epoch: number;
  leaf: number;
  counter: number;
  plan: FramePlan;
};

export const FRAME_VERSION = 1;
export const FRAME_MARKER = [0xe2, 0xee] as const;
export const KEY_BYTES = 16;
export const TAG_BYTES = 8;
export const COUNTER_MAX = 0xffff_ffff;
export const LEAF_MAX = 127;
export const SEAL_ATTEMPTS = 10;
export const MEDIA_CODES: Record<MediaKind, number> = { voice: 1, "screen-audio": 2, camera: 3, screen: 4 };

const HEAD_BYTES = 8;
const RANGE_BYTES = 6;
const TAIL_BYTES = 3;
const FIXED_BYTES = TAG_BYTES + HEAD_BYTES + TAIL_BYTES;
const RANGES_MAX = Math.floor((LEAF_MAX - FIXED_BYTES) / RANGE_BYTES);
const GAP_MAX = 1 << 28;
const LENGTH_MAX = 1 << 14;
const VP8_KEY_HEADER = 10;
const NAL_SLICE = 1;
const NAL_IDR = 5;
const NAL_SPS = 7;
const NAL_PPS = 8;

function septets(value: number, count: number): number[] {
  const bytes: number[] = [];
  let rest = value;
  for (let place = 0; place < count; place += 1) {
    bytes.unshift(0x80 | (rest % 128));
    rest = Math.floor(rest / 128);
  }
  return bytes;
}

function unseptets(bytes: Uint8Array, at: number, count: number): number | null {
  let value = 0;
  for (const byte of bytes.subarray(at, at + count)) {
    if (byte < 0x80) {
      return null;
    }
    value = value * 128 + (byte & 0x7f);
  }
  return value;
}

export function nonceFor(counter: number): Uint8Array<ArrayBuffer> {
  const nonce = new Uint8Array(12);
  new DataView(nonce.buffer).setUint32(8, counter);
  return nonce;
}

function trailerHead(epoch: number, leaf: number, counter: number, ranges: ClearRange[]): Uint8Array {
  const head = [...septets(counter, 5), ...septets(epoch % 16_384, 2), ...septets(leaf, 1)];
  let cursor = 0;
  for (const range of ranges) {
    head.push(...septets(range.at - cursor, 4), ...septets(range.length, 2));
    cursor = range.at + range.length;
  }
  return Uint8Array.from(head);
}

function associated(kind: MediaKind, head: Uint8Array, body: Uint8Array, ranges: ClearRange[]): Uint8Array<ArrayBuffer> {
  const clear = ranges.reduce((total, range) => total + range.length, 0);
  const data = new Uint8Array(2 + head.length + clear);
  data.set([FRAME_VERSION, MEDIA_CODES[kind]]);
  data.set(head, 2);
  let cursor = 2 + head.length;
  for (const range of ranges) {
    data.set(body.subarray(range.at, range.at + range.length), cursor);
    cursor += range.length;
  }
  return data;
}

function secretRanges(length: number, ranges: ClearRange[]): ClearRange[] {
  const secrets: ClearRange[] = [];
  let cursor = 0;
  for (const range of ranges) {
    if (range.at > cursor) {
      secrets.push({ at: cursor, length: range.at - cursor });
    }
    cursor = range.at + range.length;
  }
  if (length > cursor) {
    secrets.push({ at: cursor, length: length - cursor });
  }
  return secrets;
}

function gather(body: Uint8Array, ranges: ClearRange[]): Uint8Array<ArrayBuffer> {
  const joined = new Uint8Array(ranges.reduce((total, range) => total + range.length, 0));
  let cursor = 0;
  for (const range of ranges) {
    joined.set(body.subarray(range.at, range.at + range.length), cursor);
    cursor += range.length;
  }
  return joined;
}

function scatter(body: Uint8Array, ranges: ClearRange[], source: Uint8Array): void {
  let cursor = 0;
  for (const range of ranges) {
    body.set(source.subarray(cursor, cursor + range.length), range.at);
    cursor += range.length;
  }
}

export function splitUnits(bytes: Uint8Array): ClearRange[] {
  const units: ClearRange[] = [];
  let start = -1;
  let zeros = 0;
  for (let at = 0; at <= bytes.length; at += 1) {
    const end = at === bytes.length;
    if (!end && bytes[at] === 0) {
      zeros += 1;
      continue;
    }
    if (end || (bytes[at] === 1 && zeros >= 2)) {
      if (start >= 0) {
        units.push({ at: start, length: at - zeros - start });
      }
      start = at + 1;
    }
    zeros = 0;
  }
  return units;
}

function sliceHeaderLength(unit: Uint8Array): number | null {
  let at = 1;
  let zeros = 0;
  let bit = 0;
  const step = (): number | null => {
    if (bit === 0 && zeros >= 2 && unit[at] === 3) {
      at += 1;
      zeros = 0;
    }
    if (at >= unit.length) {
      return null;
    }
    const value = (unit[at] >> (7 - bit)) & 1;
    bit += 1;
    if (bit === 8) {
      zeros = unit[at] === 0 ? zeros + 1 : 0;
      bit = 0;
      at += 1;
    }
    return value;
  };
  for (let field = 0; field < 3; field += 1) {
    let leading = 0;
    let read = step();
    while (read === 0 && leading < 32) {
      leading += 1;
      read = step();
    }
    if (read !== 1) {
      return null;
    }
    for (let count = 0; count < leading; count += 1) {
      if (step() === null) {
        return null;
      }
    }
  }
  return bit === 0 ? at : at + 1;
}

function planH264(frame: Uint8Array): FramePlan | null {
  const kept: Uint8Array[] = [];
  for (const unit of splitUnits(frame)) {
    const kind = unit.length === 0 ? 0 : frame[unit.at] & 0x1f;
    if (kind === NAL_SLICE || kind === NAL_IDR || kind === NAL_SPS || kind === NAL_PPS) {
      kept.push(frame.subarray(unit.at, unit.at + unit.length));
    } else if (kind >= 2 && kind <= 4) {
      return null;
    }
  }
  if (kept.length === 0) {
    return null;
  }
  const plain = new Uint8Array(kept.reduce((total, unit) => total + 4 + unit.length, 0));
  const units: ClearRange[] = [];
  const ranges: ClearRange[] = [];
  let cursor = 0;
  for (const unit of kept) {
    const kind = unit[0] & 0x1f;
    const header = kind === NAL_SPS || kind === NAL_PPS ? unit.length : sliceHeaderLength(unit);
    if (header === null) {
      return null;
    }
    plain.set([0, 0, 0, 1], cursor);
    plain.set(unit, cursor + 4);
    units.push({ at: cursor + 4, length: unit.length });
    const last = ranges.at(-1);
    if (last !== undefined && last.at + last.length === cursor) {
      last.length += 4 + header;
    } else {
      ranges.push({ at: cursor, length: 4 + header });
    }
    cursor += 4 + unit.length;
  }
  return { plain, ranges, units };
}

export function unnamedCodec(kind: MediaKind, frame: Uint8Array): FrameCodec {
  if (kind === "voice" || kind === "screen-audio") {
    return "opus";
  }
  const start = frame[0] === 0 && frame[1] === 0 && (frame[2] === 1 || (frame[2] === 0 && frame[3] === 1));
  return start ? "h264" : "vp8";
}

export function relayedCodec(kind: MediaKind): FrameCodec {
  return kind === "voice" || kind === "screen-audio" ? "opus" : "vp8";
}

export function planFrame(codec: FrameCodec, frame: Uint8Array): FramePlan | null {
  if (codec === "h264") {
    return planH264(frame);
  }
  const wanted = codec === "opus" ? 0 : codec === "vp9" || (frame[0] & 1) === 1 ? 1 : VP8_KEY_HEADER;
  if (codec !== "opus" && frame.length < wanted) {
    return null;
  }
  return { plain: frame, ranges: wanted === 0 ? [] : [{ at: 0, length: wanted }], units: null };
}

function confusable(sealed: Uint8Array, units: ClearRange[], size: number): boolean {
  const found = splitUnits(sealed);
  return (
    found.length !== units.length ||
    found.some((unit, index) => {
      const extra = index === units.length - 1 ? size : 0;
      return unit.at !== units[index].at || unit.length !== units[index].length + extra;
    })
  );
}

export async function sealFrame(input: SealInput): Promise<Uint8Array<ArrayBuffer> | null> {
  const { key, kind, epoch, leaf, counter, plan } = input;
  const { plain, ranges, units } = plan;
  let cursor = 0;
  for (const range of ranges) {
    if (range.at - cursor >= GAP_MAX || range.length >= LENGTH_MAX) {
      return null;
    }
    cursor = range.at + range.length;
  }
  if (ranges.length > RANGES_MAX || leaf > LEAF_MAX || counter > COUNTER_MAX) {
    return null;
  }
  const head = trailerHead(epoch, leaf, counter, ranges);
  const secrets = secretRanges(plain.length, ranges);
  const ciphered = new Uint8Array(
    await crypto.subtle.encrypt(
      {
        name: "AES-GCM",
        iv: nonceFor(counter),
        additionalData: associated(kind, head, plain, ranges),
        tagLength: TAG_BYTES * 8,
      },
      key,
      gather(plain, secrets),
    ),
  );
  const size = TAG_BYTES + head.length + TAIL_BYTES;
  const sealed = new Uint8Array(plain.length + size);
  sealed.set(plain);
  scatter(sealed, secrets, ciphered);
  sealed.set(ciphered.subarray(ciphered.length - TAG_BYTES), plain.length);
  sealed.set(head, plain.length + TAG_BYTES);
  sealed.set([0x80 | size, ...FRAME_MARKER], sealed.length - TAIL_BYTES);
  return units !== null && confusable(sealed, units, size) ? null : sealed;
}

export function marked(bytes: Uint8Array): boolean {
  const end = bytes.length;
  return (
    end >= FIXED_BYTES &&
    bytes[end - 1] === FRAME_MARKER[1] &&
    bytes[end - 2] === FRAME_MARKER[0] &&
    bytes[end - 3] >= (0x80 | FIXED_BYTES)
  );
}

export function readTrailer(bytes: Uint8Array): Trailer | null {
  if (!marked(bytes)) {
    return null;
  }
  const size = bytes[bytes.length - TAIL_BYTES] & 0x7f;
  const body = bytes.length - size;
  if (body < 0 || (size - FIXED_BYTES) % RANGE_BYTES !== 0) {
    return null;
  }
  const at = body + TAG_BYTES;
  const covered = bytes.subarray(at, bytes.length - TAIL_BYTES);
  const counter = unseptets(bytes, at, 5);
  const epoch = unseptets(bytes, at + 5, 2);
  const leaf = unseptets(bytes, at + 7, 1);
  if (counter === null || epoch === null || leaf === null || counter > COUNTER_MAX) {
    return null;
  }
  const ranges: ClearRange[] = [];
  let cursor = 0;
  for (let place = HEAD_BYTES; place < covered.length; place += RANGE_BYTES) {
    const gap = unseptets(covered, place, 4);
    const length = unseptets(covered, place + 4, 2);
    if (gap === null || length === null || length === 0 || cursor + gap + length > body) {
      return null;
    }
    ranges.push({ at: cursor + gap, length });
    cursor += gap + length;
  }
  return { size, counter, epoch, leaf, ranges, tag: bytes.subarray(body, at), covered };
}

export async function openFrame(
  key: CryptoKey,
  kind: MediaKind,
  bytes: Uint8Array,
  trailer: Trailer,
): Promise<Uint8Array<ArrayBuffer> | null> {
  const body = bytes.slice(0, bytes.length - trailer.size);
  const secrets = secretRanges(body.length, trailer.ranges);
  const ciphered = new Uint8Array(secrets.reduce((total, range) => total + range.length, TAG_BYTES));
  ciphered.set(gather(body, secrets));
  ciphered.set(trailer.tag, ciphered.length - TAG_BYTES);
  try {
    const opened = await crypto.subtle.decrypt(
      {
        name: "AES-GCM",
        iv: nonceFor(trailer.counter),
        additionalData: associated(kind, trailer.covered, body, trailer.ranges),
        tagLength: TAG_BYTES * 8,
      },
      key,
      ciphered,
    );
    scatter(body, secrets, new Uint8Array(opened));
    return body;
  } catch {
    return null;
  }
}

export async function importKey(bytes: Uint8Array): Promise<CryptoKey> {
  const copied = Uint8Array.from(bytes);
  try {
    return await crypto.subtle.importKey("raw", copied, "AES-GCM", false, ["encrypt", "decrypt"]);
  } finally {
    copied.fill(0);
  }
}
