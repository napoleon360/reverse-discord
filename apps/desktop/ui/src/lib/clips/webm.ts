export type WebmBlock = { track: 1 | 2; at: number; key: boolean; data: Uint8Array };

export type WebmClip = {
  width: number;
  height: number;
  durationMs: number;
  video: readonly { at: number; key: boolean; data: Uint8Array }[];
  audio: { channels: number; sampleRate: number; preSkip: number; packets: readonly { at: number; data: Uint8Array }[] } | null;
};

type Part = Uint8Array | Part[];

const CLUSTER_SPAN_MS = 5_000;
const SEEK_PRE_ROLL_NS = 80_000_000;
const APPLICATION = "rcord";
const ID = {
  ebml: 0x1a45dfa3,
  ebmlVersion: 0x4286,
  ebmlReadVersion: 0x42f7,
  ebmlMaxIdLength: 0x42f2,
  ebmlMaxSizeLength: 0x42f3,
  docType: 0x4282,
  docTypeVersion: 0x4287,
  docTypeReadVersion: 0x4285,
  segment: 0x18538067,
  seekHead: 0x114d9b74,
  seek: 0x4dbb,
  seekId: 0x53ab,
  seekPosition: 0x53ac,
  info: 0x1549a966,
  timecodeScale: 0x2ad7b1,
  duration: 0x4489,
  muxingApp: 0x4d80,
  writingApp: 0x5741,
  tracks: 0x1654ae6b,
  trackEntry: 0xae,
  trackNumber: 0xd7,
  trackUid: 0x73c5,
  trackType: 0x83,
  flagLacing: 0x9c,
  codecId: 0x86,
  codecPrivate: 0x63a2,
  codecDelay: 0x56aa,
  seekPreRoll: 0x56bb,
  video: 0xe0,
  pixelWidth: 0xb0,
  pixelHeight: 0xba,
  audio: 0xe1,
  samplingFrequency: 0xb5,
  channels: 0x9f,
  cluster: 0x1f43b675,
  timecode: 0xe7,
  simpleBlock: 0xa3,
  cues: 0x1c53bb6b,
  cuePoint: 0xbb,
  cueTime: 0xb3,
  cueTrackPositions: 0xb7,
  cueTrack: 0xf7,
  cueClusterPosition: 0xf1,
} as const;

function sizeOf(part: Part): number {
  return part instanceof Uint8Array ? part.byteLength : part.reduce((sum: number, inner) => sum + sizeOf(inner), 0);
}

function bigEndian(value: number, bytes: number): Uint8Array {
  const out = new Uint8Array(bytes);
  let rest = value;
  for (let index = bytes - 1; index >= 0; index -= 1) {
    out[index] = rest % 256;
    rest = Math.floor(rest / 256);
  }
  return out;
}

function idBytes(id: number): Uint8Array {
  return bigEndian(id, id > 0xffffff ? 4 : id > 0xffff ? 3 : id > 0xff ? 2 : 1);
}

export function lengthBytes(size: number): Uint8Array {
  let width = 1;
  while (width < 8 && size >= 2 ** (7 * width) - 1) {
    width += 1;
  }
  const out = bigEndian(size, width);
  out[0] = (out[0] ?? 0) | (1 << (8 - width));
  return out;
}

function element(id: number, content: Part): Part {
  return [idBytes(id), lengthBytes(sizeOf(content)), content];
}

function unsigned(id: number, value: number, width?: number): Part {
  let bytes = width ?? 1;
  while (width === undefined && value >= 256 ** bytes) {
    bytes += 1;
  }
  return element(id, bigEndian(value, bytes));
}

function text(id: number, value: string): Part {
  return element(id, new TextEncoder().encode(value));
}

function float(id: number, value: number): Part {
  const out = new Uint8Array(8);
  new DataView(out.buffer).setFloat64(0, value);
  return element(id, out);
}

export function opusHead(channels: number, preSkip: number, sampleRate: number): Uint8Array {
  const head = new Uint8Array(19);
  const view = new DataView(head.buffer);
  head.set(new TextEncoder().encode("OpusHead"));
  head[8] = 1;
  head[9] = channels;
  view.setUint16(10, preSkip, true);
  view.setUint32(12, sampleRate, true);
  view.setInt16(16, 0, true);
  head[18] = 0;
  return head;
}

function tracks(clip: WebmClip): Part {
  const picture = element(ID.trackEntry, [
    unsigned(ID.trackNumber, 1),
    unsigned(ID.trackUid, 1),
    unsigned(ID.trackType, 1),
    unsigned(ID.flagLacing, 0),
    text(ID.codecId, "V_VP8"),
    element(ID.video, [unsigned(ID.pixelWidth, clip.width), unsigned(ID.pixelHeight, clip.height)]),
  ]);
  if (clip.audio === null) {
    return element(ID.tracks, picture);
  }
  const { channels, sampleRate, preSkip } = clip.audio;
  const sound = element(ID.trackEntry, [
    unsigned(ID.trackNumber, 2),
    unsigned(ID.trackUid, 2),
    unsigned(ID.trackType, 2),
    unsigned(ID.flagLacing, 0),
    text(ID.codecId, "A_OPUS"),
    element(ID.codecPrivate, opusHead(channels, preSkip, sampleRate)),
    unsigned(ID.codecDelay, Math.round((preSkip * 1e9) / 48_000)),
    unsigned(ID.seekPreRoll, SEEK_PRE_ROLL_NS),
    element(ID.audio, [float(ID.samplingFrequency, sampleRate), unsigned(ID.channels, channels)]),
  ]);
  return element(ID.tracks, [picture, sound]);
}

export function interleave(clip: WebmClip): WebmBlock[] {
  const blocks: WebmBlock[] = [
    ...clip.video.map((chunk): WebmBlock => ({ track: 1, at: Math.round(chunk.at), key: chunk.key, data: chunk.data })),
    ...(clip.audio?.packets ?? []).map((packet): WebmBlock => ({ track: 2, at: Math.round(packet.at), key: true, data: packet.data })),
  ];
  return blocks.sort((left, right) => left.at - right.at || left.track - right.track);
}

function clustersOf(blocks: readonly WebmBlock[]): { at: number; keyed: boolean; blocks: WebmBlock[] }[] {
  const clusters: { at: number; keyed: boolean; blocks: WebmBlock[] }[] = [];
  for (const block of blocks) {
    const current = clusters[clusters.length - 1];
    const keyed = block.track === 1 && block.key;
    if (current === undefined || keyed || block.at - current.at >= CLUSTER_SPAN_MS) {
      clusters.push({ at: block.at, keyed, blocks: [block] });
    } else {
      current.blocks.push(block);
    }
  }
  return clusters;
}

function simpleBlock(block: WebmBlock, clusterAt: number): Part {
  const head = new Uint8Array(4);
  head[0] = 0x80 | block.track;
  new DataView(head.buffer).setInt16(1, block.at - clusterAt);
  head[3] = block.key ? 0x80 : 0;
  return element(ID.simpleBlock, [head, block.data]);
}

function seekHead(entries: readonly { id: number; position: number }[]): Part {
  return element(
    ID.seekHead,
    entries.map(({ id, position }) => element(ID.seek, [element(ID.seekId, idBytes(id)), unsigned(ID.seekPosition, position, 8)])),
  );
}

export function muxWebm(clip: WebmClip): Uint8Array<ArrayBuffer> {
  const header = element(ID.ebml, [
    unsigned(ID.ebmlVersion, 1),
    unsigned(ID.ebmlReadVersion, 1),
    unsigned(ID.ebmlMaxIdLength, 4),
    unsigned(ID.ebmlMaxSizeLength, 8),
    text(ID.docType, "webm"),
    unsigned(ID.docTypeVersion, 4),
    unsigned(ID.docTypeReadVersion, 2),
  ]);
  const info = element(ID.info, [
    unsigned(ID.timecodeScale, 1_000_000),
    float(ID.duration, clip.durationMs),
    text(ID.muxingApp, APPLICATION),
    text(ID.writingApp, APPLICATION),
  ]);
  const described = tracks(clip);
  const listed = [
    { id: ID.info, position: 0 },
    { id: ID.tracks, position: 0 },
    { id: ID.cues, position: 0 },
  ];
  const clusters = clustersOf(interleave(clip));
  let position = sizeOf(seekHead(listed));
  const place = (index: number, part: Part): Part => {
    const entry = listed[index];
    if (entry !== undefined) {
      entry.position = position;
    }
    position += sizeOf(part);
    return part;
  };
  const body: Part[] = [place(0, info), place(1, described)];
  const cues: Part[] = [];
  for (const cluster of clusters) {
    if (cluster.keyed) {
      cues.push(
        element(ID.cuePoint, [
          unsigned(ID.cueTime, cluster.at),
          element(ID.cueTrackPositions, [unsigned(ID.cueTrack, 1), unsigned(ID.cueClusterPosition, position)]),
        ]),
      );
    }
    body.push(
      place(-1, element(ID.cluster, [unsigned(ID.timecode, cluster.at), ...cluster.blocks.map((block) => simpleBlock(block, cluster.at))])),
    );
  }
  body.push(place(2, element(ID.cues, cues)));
  const file: Part = [header, element(ID.segment, [seekHead(listed), ...body])];
  const out = new Uint8Array(sizeOf(file));
  let offset = 0;
  const write = (part: Part): void => {
    if (part instanceof Uint8Array) {
      out.set(part, offset);
      offset += part.byteLength;
    } else {
      part.forEach(write);
    }
  };
  write(file);
  return out;
}
