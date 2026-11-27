export type StatsCounters = {
  at: number;
  audioIn: number;
  audioOut: number;
  videoIn: number;
  videoOut: number;
  audioCodec: string | null;
  videoCodec: string | null;
};

export type StatsRates = {
  audioInKbps: number;
  audioOutKbps: number;
  videoInKbps: number;
  videoOutKbps: number;
};

export type TransportName = "SFU" | "P2P" | "Relais";

type Stat = Record<string, unknown>;

const CODEC_NAMES: Readonly<Record<string, string>> = {
  opus: "Opus",
  vp8: "VP8",
  vp9: "VP9",
  h264: "H.264",
  av1: "AV1",
  pcmu: "PCMU",
  pcma: "PCMA",
  g722: "G.722",
};

function count(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : 0;
}

export function codecName(mimeType: unknown, clockRate: unknown = null, channels: unknown = null): string | null {
  if (typeof mimeType !== "string" || !mimeType.includes("/")) {
    return null;
  }
  const raw = mimeType.slice(mimeType.indexOf("/") + 1);
  const name = CODEC_NAMES[raw.toLowerCase()] ?? raw;
  const details: string[] = [];
  if (typeof clockRate === "number" && clockRate > 0) {
    details.push(clockRate % 1000 === 0 ? `${clockRate / 1000} kHz` : `${clockRate} Hz`);
  }
  if (typeof channels === "number" && channels > 1) {
    details.push("stéréo");
  }
  return details.length === 0 ? name : `${name} · ${details.join(", ")}`;
}

export function readCounters(reports: ReadonlyArray<ReadonlyArray<Stat>>, at: number): StatsCounters {
  const counters: StatsCounters = {
    at,
    audioIn: 0,
    audioOut: 0,
    videoIn: 0,
    videoOut: 0,
    audioCodec: null,
    videoCodec: null,
  };
  for (const report of reports) {
    const codecs = new Map<string, string>();
    for (const stat of report) {
      if (stat.type === "codec" && typeof stat.id === "string") {
        const name = codecName(stat.mimeType, stat.clockRate, stat.channels);
        if (name !== null) {
          codecs.set(stat.id, name);
        }
      }
    }
    const used: { audio: string | null; video: string | null; audioIn: string | null; videoIn: string | null } = {
      audio: null,
      video: null,
      audioIn: null,
      videoIn: null,
    };
    for (const stat of report) {
      const codec = typeof stat.codecId === "string" ? (codecs.get(stat.codecId) ?? null) : null;
      if (stat.type === "inbound-rtp") {
        if (stat.kind === "audio") {
          counters.audioIn += count(stat.bytesReceived);
          used.audioIn ??= count(stat.bytesReceived) > 0 ? codec : null;
        } else if (stat.kind === "video") {
          counters.videoIn += count(stat.bytesReceived);
          used.videoIn ??= count(stat.bytesReceived) > 0 ? codec : null;
        }
      } else if (stat.type === "outbound-rtp") {
        if (stat.kind === "audio") {
          counters.audioOut += count(stat.bytesSent);
          used.audio ??= codec;
        } else if (stat.kind === "video") {
          counters.videoOut += count(stat.bytesSent);
          used.video ??= count(stat.bytesSent) > 0 ? codec : null;
        }
      }
    }
    counters.audioCodec ??= used.audio ?? used.audioIn;
    counters.videoCodec ??= used.video ?? used.videoIn;
  }
  return counters;
}

function kbps(before: number, after: number, elapsedMs: number): number {
  if (elapsedMs <= 0 || after < before) {
    return 0;
  }
  return ((after - before) * 8) / elapsedMs;
}

export function ratesBetween(previous: StatsCounters, next: StatsCounters): StatsRates {
  const elapsed = next.at - previous.at;
  return {
    audioInKbps: kbps(previous.audioIn, next.audioIn, elapsed),
    audioOutKbps: kbps(previous.audioOut, next.audioOut, elapsed),
    videoInKbps: kbps(previous.videoIn, next.videoIn, elapsed),
    videoOutKbps: kbps(previous.videoOut, next.videoOut, elapsed),
  };
}

export function transportName(mode: "sfu" | "p2p" | null, transport: "pending" | "direct" | "relay"): TransportName | null {
  if (transport === "relay") {
    return "Relais";
  }
  if (transport === "pending" || mode === null) {
    return null;
  }
  return mode === "sfu" ? "SFU" : "P2P";
}

export function formatKbps(value: number | null): string {
  if (value === null || !Number.isFinite(value)) {
    return "—";
  }
  if (value >= 1000) {
    return `${(value / 1000).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} Mbit/s`;
  }
  return `${Math.round(value)} kbit/s`;
}
