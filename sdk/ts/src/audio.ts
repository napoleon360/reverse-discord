import { OPUS_SILENCE, VoiceLimits, isBotOpusPacket } from "./constants.ts";
import { VoiceError } from "./errors.ts";

export type ByteSource = Uint8Array | Iterable<Uint8Array> | AsyncIterable<Uint8Array> | ReadableStream<Uint8Array>;

export interface OpusHead {
  version: number;
  channels: number;
  preSkip: number;
  sampleRate: number;
  outputGain: number;
  mappingFamily: number;
}

const OGG_MAGIC = [0x4f, 0x67, 0x67, 0x53];
const HEADER_BYTES = 27;
const CONTINUED = 0x01;
const FIRST_PAGE = 0x02;
const LAST_PAGE = 0x04;
const SAMPLES_PER_FRAME = 960;

const CRC_TABLE = ((): Uint32Array => {
  const table = new Uint32Array(256);
  for (let index = 0; index < 256; index += 1) {
    let value = index << 24;
    for (let bit = 0; bit < 8; bit += 1) {
      value = (value & 0x80000000) !== 0 ? (value << 1) ^ 0x04c11db7 : value << 1;
    }
    table[index] = value >>> 0;
  }
  return table;
})();

export function oggCrc(bytes: Uint8Array): number {
  let crc = 0;
  for (const byte of bytes) {
    crc = ((crc << 8) ^ (CRC_TABLE[((crc >>> 24) ^ byte) & 0xff] as number)) >>> 0;
  }
  return crc >>> 0;
}

function concat(parts: readonly Uint8Array[]): Uint8Array {
  const total = parts.reduce((sum, part) => sum + part.length, 0);
  const joined = new Uint8Array(total);
  let offset = 0;
  for (const part of parts) {
    joined.set(part, offset);
    offset += part.length;
  }
  return joined;
}

function ascii(bytes: Uint8Array, start: number, length: number): string {
  return String.fromCharCode(...bytes.subarray(start, start + length));
}

export function parseOpusHead(packet: Uint8Array): OpusHead {
  if (packet.length < 19 || ascii(packet, 0, 8) !== "OpusHead") {
    throw new VoiceError("the Ogg stream does not start with an OpusHead packet");
  }
  const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
  return {
    version: packet[8] as number,
    channels: packet[9] as number,
    preSkip: view.getUint16(10, true),
    sampleRate: view.getUint32(12, true),
    outputGain: view.getInt16(16, true),
    mappingFamily: packet[18] as number,
  };
}

export class OggOpusDemuxer {
  #pending: Uint8Array = new Uint8Array(0);
  #partial: Uint8Array[] = [];
  #headers = 0;
  #head: OpusHead | null = null;
  #verifyCrc: boolean;

  constructor(options: { verifyCrc?: boolean } = {}) {
    this.#verifyCrc = options.verifyCrc !== false;
  }

  get head(): OpusHead | null {
    return this.#head;
  }

  push(chunk: Uint8Array): Uint8Array[] {
    this.#pending = this.#pending.length === 0 ? new Uint8Array(chunk) : concat([this.#pending, chunk]);
    const packets: Uint8Array[] = [];
    let offset = 0;
    for (;;) {
      const page = this.#page(offset);
      if (page === null) {
        break;
      }
      offset = page.end;
      for (const packet of page.packets) {
        this.#emit(packet, packets);
      }
    }
    this.#pending = this.#pending.slice(offset);
    return packets;
  }

  end(): void {
    if (this.#pending.length > 0 || this.#partial.length > 0) {
      throw new VoiceError("the Ogg stream ends in the middle of a page or a packet");
    }
    if (this.#headers < 2) {
      throw new VoiceError("the Ogg stream holds no Opus header");
    }
  }

  #emit(packet: Uint8Array, out: Uint8Array[]): void {
    if (this.#headers === 0) {
      this.#head = parseOpusHead(packet);
      this.#headers = 1;
      return;
    }
    if (this.#headers === 1) {
      if (ascii(packet, 0, 8) !== "OpusTags") {
        throw new VoiceError("the second Ogg packet must be OpusTags");
      }
      this.#headers = 2;
      return;
    }
    out.push(packet);
  }

  #page(offset: number): { end: number; packets: Uint8Array[] } | null {
    const bytes = this.#pending;
    for (let index = 0; index < 4 && offset + index < bytes.length; index += 1) {
      if (bytes[offset + index] !== OGG_MAGIC[index]) {
        throw new VoiceError("the stream is not an Ogg container (missing OggS)");
      }
    }
    if (bytes.length - offset < HEADER_BYTES) {
      return null;
    }
    const segments = bytes[offset + 26] as number;
    if (bytes.length - offset < HEADER_BYTES + segments) {
      return null;
    }
    const lacing = bytes.subarray(offset + HEADER_BYTES, offset + HEADER_BYTES + segments);
    const bodyLength = lacing.reduce((sum, value) => sum + value, 0);
    const end = offset + HEADER_BYTES + segments + bodyLength;
    if (bytes.length < end) {
      return null;
    }
    if (this.#verifyCrc) {
      const page = new Uint8Array(bytes.subarray(offset, end));
      const announced = new DataView(page.buffer, page.byteOffset, page.byteLength).getUint32(22, true);
      page.fill(0, 22, 26);
      if (oggCrc(page) !== announced) {
        throw new VoiceError("an Ogg page failed its CRC check");
      }
    }
    const flags = bytes[offset + 5] as number;
    if ((flags & CONTINUED) === 0 && this.#partial.length > 0) {
      throw new VoiceError("an Ogg packet was cut without a continuation page");
    }
    const packets: Uint8Array[] = [];
    let cursor = offset + HEADER_BYTES + segments;
    for (const size of lacing) {
      this.#partial.push(bytes.slice(cursor, cursor + size));
      cursor += size;
      if (size < 255) {
        packets.push(concat(this.#partial));
        this.#partial = [];
      }
    }
    return { end, packets };
  }
}

async function* chunksOf(source: ByteSource): AsyncGenerator<Uint8Array> {
  if (source instanceof Uint8Array) {
    yield source;
    return;
  }
  if (typeof ReadableStream !== "undefined" && source instanceof ReadableStream) {
    const reader = source.getReader();
    try {
      for (;;) {
        const next = await reader.read();
        if (next.done) {
          return;
        }
        yield next.value;
      }
    } finally {
      reader.releaseLock();
    }
  }
  if (Symbol.asyncIterator in source) {
    for await (const chunk of source as AsyncIterable<Uint8Array>) {
      yield chunk;
    }
    return;
  }
  for (const chunk of source as Iterable<Uint8Array>) {
    yield chunk;
  }
}

export async function* oggOpusPackets(source: ByteSource, options: { verifyCrc?: boolean } = {}): AsyncGenerator<Uint8Array> {
  const demuxer = new OggOpusDemuxer(options);
  for await (const chunk of chunksOf(source)) {
    for (const packet of demuxer.push(chunk)) {
      yield packet;
    }
  }
  demuxer.end();
}

export function readOggOpus(bytes: Uint8Array): { head: OpusHead; packets: Uint8Array[] } {
  const demuxer = new OggOpusDemuxer();
  const packets = demuxer.push(bytes);
  demuxer.end();
  const head = demuxer.head;
  if (head === null) {
    throw new VoiceError("the Ogg stream holds no OpusHead");
  }
  return { head, packets };
}

function opusHead(channels: number, preSkip: number, sampleRate: number): Uint8Array {
  const packet = new Uint8Array(19);
  packet.set([...("OpusHead" as string)].map((char) => char.charCodeAt(0)));
  const view = new DataView(packet.buffer);
  packet[8] = 1;
  packet[9] = channels;
  view.setUint16(10, preSkip, true);
  view.setUint32(12, sampleRate, true);
  view.setInt16(16, 0, true);
  packet[18] = 0;
  return packet;
}

function opusTags(vendor: string): Uint8Array {
  const encoded = new TextEncoder().encode(vendor);
  const packet = new Uint8Array(8 + 4 + encoded.length + 4);
  packet.set([...("OpusTags" as string)].map((char) => char.charCodeAt(0)));
  const view = new DataView(packet.buffer);
  view.setUint32(8, encoded.length, true);
  packet.set(encoded, 12);
  view.setUint32(12 + encoded.length, 0, true);
  return packet;
}

function page(packets: readonly Uint8Array[], flags: number, granule: bigint, serial: number, sequence: number): Uint8Array {
  const lacing: number[] = [];
  for (const packet of packets) {
    let remaining = packet.length;
    while (remaining >= 255) {
      lacing.push(255);
      remaining -= 255;
    }
    lacing.push(remaining);
  }
  if (lacing.length > 255) {
    throw new VoiceError("an Ogg page holds at most 255 segments");
  }
  const body = concat(packets);
  const bytes = new Uint8Array(HEADER_BYTES + lacing.length + body.length);
  bytes.set(OGG_MAGIC, 0);
  bytes[4] = 0;
  bytes[5] = flags;
  const view = new DataView(bytes.buffer);
  view.setBigInt64(6, granule, true);
  view.setUint32(14, serial, true);
  view.setUint32(18, sequence, true);
  bytes[26] = lacing.length;
  bytes.set(lacing, HEADER_BYTES);
  bytes.set(body, HEADER_BYTES + lacing.length);
  view.setUint32(22, oggCrc(bytes), true);
  return bytes;
}

export interface OggOpusWriteOptions {
  channels?: number;
  preSkip?: number;
  sampleRate?: number;
  serial?: number;
  vendor?: string;
  packetsPerPage?: number;
}

export function encodeOggOpus(packets: readonly Uint8Array[], options: OggOpusWriteOptions = {}): Uint8Array {
  const serial = options.serial ?? 0x72636f72;
  const perPage = Math.max(1, Math.min(options.packetsPerPage ?? 50, 50));
  const pages: Uint8Array[] = [
    page([opusHead(options.channels ?? 2, options.preSkip ?? 312, options.sampleRate ?? 48_000)], FIRST_PAGE, 0n, serial, 0),
    page([opusTags(options.vendor ?? "rcord-bot")], 0, 0n, serial, 1),
  ];
  let granule = 0n;
  let sequence = 2;
  for (let start = 0; start < packets.length; start += perPage) {
    const group = packets.slice(start, start + perPage);
    granule += BigInt(group.length * SAMPLES_PER_FRAME);
    const last = start + perPage >= packets.length;
    pages.push(page(group, last ? LAST_PAGE : 0, granule, serial, sequence));
    sequence += 1;
  }
  if (packets.length === 0) {
    pages.push(page([], LAST_PAGE, 0n, serial, sequence));
  }
  return concat(pages);
}

export function* silence(frames: number): Generator<Uint8Array> {
  for (let index = 0; index < frames; index += 1) {
    yield OPUS_SILENCE;
  }
}

export function assertBotPacket(packet: Uint8Array, index: number): Uint8Array {
  if (!isBotOpusPacket(packet)) {
    throw new VoiceError(
      `packet ${index} is not a single 20 ms Opus packet of at most ${VoiceLimits.PACKET_MAX_BYTES} bytes: encode with frame_duration 20`,
    );
  }
  return packet;
}

export interface SineWaveOptions {
  frequency?: number;
  seconds?: number;
  sampleRate?: number;
  channels?: number;
  volume?: number;
  chunkMs?: number;
}

export function* sineWave(options: SineWaveOptions = {}): Generator<Uint8Array> {
  const frequency = options.frequency ?? 440;
  const sampleRate = options.sampleRate ?? 48_000;
  const channels = options.channels ?? 2;
  const volume = Math.max(0, Math.min(options.volume ?? 0.3, 1));
  const total = Math.round((options.seconds ?? 1) * sampleRate);
  const chunk = Math.max(1, Math.round(((options.chunkMs ?? 20) * sampleRate) / 1000));
  for (let start = 0; start < total; start += chunk) {
    const count = Math.min(chunk, total - start);
    const bytes = new Uint8Array(count * channels * 2);
    const view = new DataView(bytes.buffer);
    for (let index = 0; index < count; index += 1) {
      const sample = Math.round(Math.sin((2 * Math.PI * frequency * (start + index)) / sampleRate) * volume * 32_767);
      for (let channel = 0; channel < channels; channel += 1) {
        view.setInt16((index * channels + channel) * 2, sample, true);
      }
    }
    yield bytes;
  }
}

export interface SpawnedProcess {
  stdout: AsyncIterable<Uint8Array> | null;
  stdin: { write(chunk: Uint8Array): unknown; end(): unknown } | null;
  kill(): boolean;
}

export type SpawnLike = (
  command: string,
  args: readonly string[],
  options: { stdio: ["pipe" | "ignore", "pipe", "ignore"]; windowsHide: boolean },
) => SpawnedProcess;

export interface FfmpegOptions {
  ffmpeg?: string;
  bitrate?: string;
  channels?: number;
  pcm?: { sampleRate?: number; channels?: number };
  extraInputArgs?: readonly string[];
  protocols?: readonly string[];
}

const WEB_PROTOCOLS = ["http", "https", "tcp", "tls", "crypto", "httpproxy", "data"] as const;
const FILE_PROTOCOLS = ["file", "pipe", "crypto", "data"] as const;

function ffmpegProtocols(input: string): readonly string[] {
  return /^https?:\/\//i.test(input) ? WEB_PROTOCOLS : FILE_PROTOCOLS;
}

export type FfmpegInput = string | Iterable<Uint8Array> | AsyncIterable<Uint8Array>;

export async function* ffmpegOpus(spawn: SpawnLike, input: FfmpegInput, options: FfmpegOptions = {}): AsyncGenerator<Uint8Array> {
  const piped = typeof input !== "string";
  const pcm = options.pcm ?? {};
  const source = piped
    ? ["-f", "s16le", "-ar", String(pcm.sampleRate ?? 48_000), "-ac", String(pcm.channels ?? 2), "-i", "pipe:0"]
    : [
        "-protocol_whitelist",
        (options.protocols ?? ffmpegProtocols(input)).join(","),
        ...(options.extraInputArgs ?? []),
        "-i",
        input,
      ];
  const args = [
    "-hide_banner",
    "-loglevel",
    "error",
    ...source,
    "-vn",
    "-ac",
    String(options.channels ?? 2),
    "-ar",
    "48000",
    "-c:a",
    "libopus",
    "-b:a",
    options.bitrate ?? "96k",
    "-frame_duration",
    "20",
    "-application",
    "audio",
    "-f",
    "ogg",
    "pipe:1",
  ];
  const child = spawn(options.ffmpeg ?? "ffmpeg", args, { stdio: [piped ? "pipe" : "ignore", "pipe", "ignore"], windowsHide: true });
  if (child.stdout === null) {
    child.kill();
    throw new VoiceError("ffmpeg did not expose its standard output");
  }
  const feeding =
    typeof input === "string" || child.stdin === null
      ? Promise.resolve()
      : (async (): Promise<void> => {
          const stdin = child.stdin;
          if (stdin === null) {
            return;
          }
          for await (const chunk of chunksOf(input)) {
            stdin.write(chunk);
          }
          stdin.end();
        })();
  feeding.catch(() => child.kill());
  try {
    yield* oggOpusPackets(child.stdout);
  } finally {
    child.kill();
  }
}

export const AudioFrames = {
  SAMPLES_PER_FRAME,
  SAMPLE_RATE: 48_000,
  FRAME_MS: VoiceLimits.FRAME_MS,
} as const;
