export const SEALED_MAGIC = [0x52, 0x43, 0x46, 0x32] as const;
export const SEALED_HEADER_BYTES = 24;
export const SEALED_RECORD_BYTES = 1024 * 1024;
export const SEALED_RECORD_MIN_BYTES = 64 * 1024;
export const SEALED_RECORD_MAX_BYTES = 4 * 1024 * 1024;
export const SEALED_TAG_BYTES = 16;
export const SEALED_KEY_BYTES = 32;
export const SEALED_NONCE_BYTES = 12;
export const SEALED_FILE_ID_BYTES = 16;
export const SEALED_BROKEN = "Fichier chiffré altéré ou incomplet.";

const AAD_LABEL = "rcord-file-v2:";

export type SealPlan = {
  key: Uint8Array<ArrayBuffer>;
  iv: Uint8Array<ArrayBuffer>;
  fid: Uint8Array<ArrayBuffer>;
  record: number;
  dmId: string;
  size: number;
};

export type PlainSource = (start: number, end: number) => Promise<Uint8Array<ArrayBuffer>>;

const ROUND = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
  0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
  0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
  0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
  0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
  0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
  0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
  0xc67178f2,
]);

export class Sha256 {
  private readonly state = new Uint32Array([
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
  ]);
  private readonly words = new Uint32Array(64);
  private readonly block = new Uint8Array(64);
  private filled = 0;
  private total = 0;

  update(bytes: Uint8Array): void {
    let offset = 0;
    this.total += bytes.length;
    if (this.filled > 0) {
      const take = Math.min(64 - this.filled, bytes.length);
      this.block.set(bytes.subarray(0, take), this.filled);
      this.filled += take;
      offset = take;
      if (this.filled < 64) {
        return;
      }
      this.compress(this.block, 0);
      this.filled = 0;
    }
    while (offset + 64 <= bytes.length) {
      this.compress(bytes, offset);
      offset += 64;
    }
    if (offset < bytes.length) {
      this.block.set(bytes.subarray(offset), 0);
      this.filled = bytes.length - offset;
    }
  }

  digest(): Uint8Array<ArrayBuffer> {
    const bits = this.total * 8;
    const tail = new Uint8Array(this.filled < 56 ? 64 : 128);
    tail.set(this.block.subarray(0, this.filled), 0);
    tail[this.filled] = 0x80;
    const view = new DataView(tail.buffer);
    view.setUint32(tail.length - 8, Math.floor(bits / 0x100000000));
    view.setUint32(tail.length - 4, bits >>> 0);
    for (let offset = 0; offset < tail.length; offset += 64) {
      this.compress(tail, offset);
    }
    const out = new Uint8Array(32);
    const writer = new DataView(out.buffer);
    for (let index = 0; index < 8; index += 1) {
      writer.setUint32(index * 4, this.state[index]);
    }
    return out;
  }

  private compress(bytes: Uint8Array, offset: number): void {
    const words = this.words;
    for (let index = 0; index < 16; index += 1) {
      const at = offset + index * 4;
      words[index] = (bytes[at] << 24) | (bytes[at + 1] << 16) | (bytes[at + 2] << 8) | bytes[at + 3];
    }
    for (let index = 16; index < 64; index += 1) {
      const low = words[index - 15];
      const high = words[index - 2];
      const s0 = ((low >>> 7) | (low << 25)) ^ ((low >>> 18) | (low << 14)) ^ (low >>> 3);
      const s1 = ((high >>> 17) | (high << 15)) ^ ((high >>> 19) | (high << 13)) ^ (high >>> 10);
      words[index] = (words[index - 16] + s0 + words[index - 7] + s1) | 0;
    }
    let a = this.state[0];
    let b = this.state[1];
    let c = this.state[2];
    let d = this.state[3];
    let e = this.state[4];
    let f = this.state[5];
    let g = this.state[6];
    let h = this.state[7];
    for (let index = 0; index < 64; index += 1) {
      const sum1 = ((e >>> 6) | (e << 26)) ^ ((e >>> 11) | (e << 21)) ^ ((e >>> 25) | (e << 7));
      const choice = (e & f) ^ (~e & g);
      const first = (h + sum1 + choice + ROUND[index] + words[index]) | 0;
      const sum0 = ((a >>> 2) | (a << 30)) ^ ((a >>> 13) | (a << 19)) ^ ((a >>> 22) | (a << 10));
      const majority = (a & b) ^ (a & c) ^ (b & c);
      const second = (sum0 + majority) | 0;
      h = g;
      g = f;
      f = e;
      e = (d + first) | 0;
      d = c;
      c = b;
      b = a;
      a = (first + second) | 0;
    }
    this.state[0] = (this.state[0] + a) | 0;
    this.state[1] = (this.state[1] + b) | 0;
    this.state[2] = (this.state[2] + c) | 0;
    this.state[3] = (this.state[3] + d) | 0;
    this.state[4] = (this.state[4] + e) | 0;
    this.state[5] = (this.state[5] + f) | 0;
    this.state[6] = (this.state[6] + g) | 0;
    this.state[7] = (this.state[7] + h) | 0;
  }
}

export function toHex(bytes: Uint8Array): string {
  let text = "";
  for (const byte of bytes) {
    text += byte.toString(16).padStart(2, "0");
  }
  return text;
}

function subtle(): SubtleCrypto {
  return globalThis.crypto.subtle;
}

export function recordCount(size: number, record: number): number {
  return Math.max(1, Math.ceil(size / record));
}

export function sealedLength(size: number, record = SEALED_RECORD_BYTES): number {
  return SEALED_HEADER_BYTES + size + recordCount(size, record) * SEALED_TAG_BYTES;
}

export function newSealPlan(dmId: string, size: number, record = SEALED_RECORD_BYTES): SealPlan {
  const random = (length: number): Uint8Array<ArrayBuffer> => globalThis.crypto.getRandomValues(new Uint8Array(length));
  return {
    key: random(SEALED_KEY_BYTES),
    iv: random(SEALED_NONCE_BYTES),
    fid: random(SEALED_FILE_ID_BYTES),
    record,
    dmId,
    size,
  };
}

export function sealedHeader(plan: SealPlan): Uint8Array<ArrayBuffer> {
  const header = new Uint8Array(SEALED_HEADER_BYTES);
  header.set(SEALED_MAGIC, 0);
  new DataView(header.buffer).setUint32(4, plan.record);
  header.set(plan.fid, 8);
  return header;
}

function nonceFor(iv: Uint8Array, index: number): Uint8Array<ArrayBuffer> {
  const nonce = new Uint8Array(SEALED_NONCE_BYTES);
  nonce.set(iv, 0);
  const counter = new Uint8Array(8);
  new DataView(counter.buffer).setBigUint64(0, BigInt(index));
  for (let at = 0; at < 8; at += 1) {
    nonce[4 + at] ^= counter[at];
  }
  return nonce;
}

function aadFor(dmId: string, header: Uint8Array, index: number, last: boolean): Uint8Array<ArrayBuffer> {
  const label = new TextEncoder().encode(`${AAD_LABEL}${dmId}:`);
  const aad = new Uint8Array(label.length + header.length + 9);
  aad.set(label, 0);
  aad.set(header, label.length);
  new DataView(aad.buffer).setBigUint64(label.length + header.length, BigInt(index));
  aad[aad.length - 1] = last ? 1 : 0;
  return aad;
}

async function importKey(raw: Uint8Array<ArrayBuffer>, usage: KeyUsage): Promise<CryptoKey> {
  return subtle().importKey("raw", raw, { name: "AES-GCM" }, false, [usage]);
}

function recordBounds(plan: SealPlan, index: number): { plainStart: number; plainEnd: number; sealedStart: number; sealedEnd: number } {
  const plainStart = index * plan.record;
  const plainEnd = Math.min(plan.size, plainStart + plan.record);
  const sealedStart = SEALED_HEADER_BYTES + index * (plan.record + SEALED_TAG_BYTES);
  return { plainStart, plainEnd, sealedStart, sealedEnd: sealedStart + (plainEnd - plainStart) + SEALED_TAG_BYTES };
}

export class SealedWriter {
  private key: Promise<CryptoKey> | null = null;
  private readonly plan: SealPlan;
  private readonly header: Uint8Array<ArrayBuffer>;
  private readonly count: number;

  constructor(plan: SealPlan) {
    this.plan = plan;
    this.header = sealedHeader(plan);
    this.count = recordCount(plan.size, plan.record);
  }

  get length(): number {
    return sealedLength(this.plan.size, this.plan.record);
  }

  async seal(index: number, plain: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
    this.key ??= importKey(this.plan.key, "encrypt");
    const last = index === this.count - 1;
    const sealed = await subtle().encrypt(
      { name: "AES-GCM", iv: nonceFor(this.plan.iv, index), additionalData: aadFor(this.plan.dmId, this.header, index, last) },
      await this.key,
      plain,
    );
    return new Uint8Array(sealed);
  }

  async range(source: PlainSource, start: number, end: number): Promise<Uint8Array<ArrayBuffer>> {
    const stop = Math.min(end, this.length);
    if (start < 0 || start >= stop) {
      return new Uint8Array(0);
    }
    const out = new Uint8Array(stop - start);
    if (start < SEALED_HEADER_BYTES) {
      const piece = this.header.subarray(start, Math.min(stop, SEALED_HEADER_BYTES));
      out.set(piece, 0);
    }
    const span = this.plan.record + SEALED_TAG_BYTES;
    const first = Math.max(0, Math.floor((Math.max(start, SEALED_HEADER_BYTES) - SEALED_HEADER_BYTES) / span));
    const lastIndex = Math.min(this.count - 1, Math.floor((stop - 1 - SEALED_HEADER_BYTES) / span));
    for (let index = first; index <= lastIndex && stop > SEALED_HEADER_BYTES; index += 1) {
      const bounds = recordBounds(this.plan, index);
      const sealed = await this.seal(index, await source(bounds.plainStart, bounds.plainEnd));
      const from = Math.max(start, bounds.sealedStart);
      const to = Math.min(stop, bounds.sealedEnd);
      out.set(sealed.subarray(from - bounds.sealedStart, to - bounds.sealedStart), from - start);
    }
    return out;
  }
}

export type OpenPlan = {
  key: Uint8Array<ArrayBuffer>;
  iv: Uint8Array<ArrayBuffer>;
  fid: Uint8Array<ArrayBuffer>;
  record: number;
  dmId: string;
  size: number;
  digest: Uint8Array<ArrayBuffer>;
};

export class SealedReader {
  private parts: Uint8Array[] = [];
  private buffered = 0;
  private header: Uint8Array<ArrayBuffer> | null = null;
  private index = 0;
  private received = 0;
  private readonly hash = new Sha256();
  private readonly count: number;
  private key: Promise<CryptoKey> | null = null;
  private readonly plan: OpenPlan;

  constructor(plan: OpenPlan) {
    this.plan = plan;
    if (plan.record < SEALED_RECORD_MIN_BYTES || plan.record > SEALED_RECORD_MAX_BYTES || plan.size < 0) {
      throw new Error(SEALED_BROKEN);
    }
    this.count = recordCount(plan.size, plan.record);
  }

  get expected(): number {
    return sealedLength(this.plan.size, this.plan.record);
  }

  async push(bytes: Uint8Array): Promise<Uint8Array<ArrayBuffer>[]> {
    this.received += bytes.length;
    if (this.received > this.expected) {
      throw new Error(SEALED_BROKEN);
    }
    this.hash.update(bytes);
    this.parts.push(bytes);
    this.buffered += bytes.length;
    const opened: Uint8Array<ArrayBuffer>[] = [];
    if (this.header === null) {
      if (this.buffered < SEALED_HEADER_BYTES) {
        return opened;
      }
      const header = this.take(SEALED_HEADER_BYTES);
      const view = new DataView(header.buffer);
      const fid = header.subarray(8, 24);
      const sameFid = fid.every((value, at) => value === this.plan.fid[at]);
      if (!SEALED_MAGIC.every((value, at) => header[at] === value) || view.getUint32(4) !== this.plan.record || !sameFid) {
        throw new Error(SEALED_BROKEN);
      }
      this.header = header;
    }
    while (this.index < this.count) {
      const plain = Math.min(this.plan.record, this.plan.size - this.index * this.plan.record);
      const span = plain + SEALED_TAG_BYTES;
      if (this.buffered < span) {
        break;
      }
      const sealed = this.take(span);
      opened.push(await this.open(this.index, sealed));
      this.index += 1;
    }
    return opened;
  }

  async finish(): Promise<void> {
    if (this.header === null || this.index !== this.count || this.buffered > 0 || this.received !== this.expected) {
      throw new Error(SEALED_BROKEN);
    }
    const digest = this.hash.digest();
    let difference = digest.length ^ this.plan.digest.length;
    for (let at = 0; at < digest.length; at += 1) {
      difference |= digest[at] ^ (this.plan.digest[at] ?? 0);
    }
    if (difference !== 0) {
      throw new Error(SEALED_BROKEN);
    }
  }

  private take(length: number): Uint8Array<ArrayBuffer> {
    const out = new Uint8Array(length);
    let filled = 0;
    while (filled < length) {
      const head = this.parts[0];
      const need = length - filled;
      if (head.length <= need) {
        out.set(head, filled);
        filled += head.length;
        this.parts.shift();
      } else {
        out.set(head.subarray(0, need), filled);
        this.parts[0] = head.subarray(need);
        filled += need;
      }
    }
    this.buffered -= length;
    return out;
  }

  private async open(index: number, sealed: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
    this.key ??= importKey(this.plan.key, "decrypt");
    const header = this.header ?? new Uint8Array(0);
    try {
      const plain = await subtle().decrypt(
        {
          name: "AES-GCM",
          iv: nonceFor(this.plan.iv, index),
          additionalData: aadFor(this.plan.dmId, header, index, index === this.count - 1),
        },
        await this.key,
        sealed,
      );
      return new Uint8Array(plain);
    } catch {
      throw new Error(SEALED_BROKEN);
    }
  }
}

export async function sealedDigest(writer: SealedWriter, source: PlainSource, step: number, progress?: (done: number) => void): Promise<Uint8Array<ArrayBuffer>> {
  const hash = new Sha256();
  for (let start = 0; start < writer.length; start += step) {
    const piece = await writer.range(source, start, Math.min(writer.length, start + step));
    hash.update(piece);
    progress?.(start + piece.length);
  }
  return hash.digest();
}
