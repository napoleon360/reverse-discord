import type { SealPhase, SealView } from "./sealView";

export type StatsCounters = {
  at: number;
  audioIn: number;
  audioOut: number;
  videoIn: number;
  videoOut: number;
  audioPacketsSent: number;
  audioRemoteLost: number;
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
    audioPacketsSent: 0,
    audioRemoteLost: 0,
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
      } else if (stat.type === "remote-inbound-rtp" && stat.kind === "audio") {
        counters.audioRemoteLost += count(stat.packetsLost);
      } else if (stat.type === "outbound-rtp") {
        if (stat.kind === "audio") {
          counters.audioOut += count(stat.bytesSent);
          counters.audioPacketsSent += count(stat.packetsSent);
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

export function turnRoute(stats: ReadonlyArray<Stat>): string | null {
  const transport = stats.find((stat) => stat.type === "transport");
  const pairId = typeof transport?.selectedCandidatePairId === "string" ? transport.selectedCandidatePairId : null;
  const pair = stats.find((stat) =>
    stat.type === "candidate-pair" && (pairId === null ? stat.nominated === true && stat.state === "succeeded" : stat.id === pairId),
  );
  const local = pair === undefined ? undefined : stats.find((stat) => stat.type === "local-candidate" && stat.id === pair.localCandidateId);
  if (local?.candidateType !== "relay") {
    return null;
  }
  return typeof local.relayProtocol === "string" && local.relayProtocol !== ""
    ? `TURN (${local.relayProtocol.toUpperCase()})`
    : "TURN";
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

export function outboundLoss(previous: StatsCounters, next: StatsCounters): number | null {
  const sent = next.audioPacketsSent - previous.audioPacketsSent;
  if (sent <= 0) {
    return null;
  }
  const lost = Math.max(next.audioRemoteLost - previous.audioRemoteLost, 0);
  return Math.min((lost * 100) / sent, 100);
}

export type LinkSecurity = {
  dtlsState: string | null;
  srtpCipher: string | null;
  dtlsCipher: string | null;
  tlsVersion: string | null;
  algorithm: string | null;
  localFingerprint: string | null;
  remoteFingerprint: string | null;
};

function textOf(value: unknown): string | null {
  return typeof value === "string" && value.trim() !== "" ? value : null;
}

export function linkSecurity(report: ReadonlyArray<Stat>): LinkSecurity | null {
  const transport = report.find((stat) => stat.type === "transport");
  if (transport === undefined) {
    return null;
  }
  const certificate = (id: unknown): Stat | undefined =>
    typeof id === "string" ? report.find((stat) => stat.type === "certificate" && stat.id === id) : undefined;
  const local = certificate(transport.localCertificateId);
  const remote = certificate(transport.remoteCertificateId);
  return {
    dtlsState: textOf(transport.dtlsState),
    srtpCipher: textOf(transport.srtpCipher),
    dtlsCipher: textOf(transport.dtlsCipher),
    tlsVersion: textOf(transport.tlsVersion),
    algorithm: textOf(remote?.fingerprintAlgorithm) ?? textOf(local?.fingerprintAlgorithm),
    localFingerprint: textOf(local?.fingerprint),
    remoteFingerprint: textOf(remote?.fingerprint),
  };
}

export function securedLink(link: LinkSecurity | null): boolean {
  return link !== null && link.dtlsState === "connected" && link.srtpCipher !== null;
}

export type EncryptionTone = "ok" | "warn" | "bad" | "pending";

export type EncryptionInput = {
  mode: "sfu" | "p2p" | null;
  transport: "pending" | "direct" | "relay";
  relayedPeers: number;
  videoRelayed: boolean;
  relaySecure: boolean;
  links: ReadonlyArray<LinkSecurity | null>;
  seal?: SealView | null;
};

const SEAL_TONES: Record<SealPhase, EncryptionTone> = {
  ready: "ok",
  suspect: "bad",
  switching: "pending",
  alone: "pending",
  pending: "pending",
  failed: "bad",
};

export type EncryptionStatus = { tone: EncryptionTone; label: string; detail: string; peerToPeer: boolean };

function relayPath(secure: boolean): string {
  return secure
    ? "chiffré par TLS jusqu'au serveur, qui le déchiffre pour le retransmettre"
    : "en clair (ws://) jusqu'au serveur";
}

export function encryptionStatus(input: EncryptionInput): EncryptionStatus {
  if (input.seal) {
    const { phase, label, detail } = input.seal;
    return { tone: SEAL_TONES[phase], label, detail, peerToPeer: input.mode === "p2p" && phase === "ready" };
  }
  if (input.transport === "pending" || input.mode === null) {
    return { tone: "pending", label: "Chiffrement en cours de vérification", detail: "La liaison vocale n'est pas encore établie.", peerToPeer: false };
  }
  if (input.transport === "relay") {
    return input.relaySecure
      ? {
          tone: "warn",
          label: "Chiffré en transit (TLS) jusqu'au serveur",
          detail: `Le son passe par le relais du serveur : ${relayPath(true)}. Ce n'est pas un chiffrement de bout en bout.`,
          peerToPeer: false,
        }
      : {
          tone: "bad",
          label: "Non chiffré : relais du serveur en clair",
          detail: `Le son passe par le relais du serveur, ${relayPath(false)}.`,
          peerToPeer: false,
        };
  }
  if (input.links.length === 0 || !input.links.every(securedLink)) {
    return {
      tone: "pending",
      label: "Chiffrement en cours de vérification",
      detail: "Aucune liaison WebRTC n'a encore confirmé sa négociation DTLS-SRTP.",
      peerToPeer: false,
    };
  }
  const cipher = input.links.find((link) => link?.srtpCipher)?.srtpCipher ?? "SRTP";
  if (input.relayedPeers > 0 || input.videoRelayed) {
    const parts: string[] = [];
    if (input.relayedPeers > 0) {
      parts.push(`${input.relayedPeers} participant${input.relayedPeers > 1 ? "s" : ""}`);
    }
    if (input.videoRelayed) {
      parts.push("la vidéo");
    }
    const secured =
      input.mode === "sfu"
        ? `La voix part chiffrée ${cipher} jusqu'au serveur vocal`
        : `Les liaisons directes sont chiffrées ${cipher} de pair à pair`;
    return {
      tone: input.relaySecure ? "warn" : "bad",
      label: "Chiffrement mixte",
      detail: `${secured}, mais ${parts.join(" et ")} ${parts.length > 1 || input.relayedPeers > 1 ? "passent" : "passe"} par le relais du serveur, ${relayPath(input.relaySecure)}.`,
      peerToPeer: false,
    };
  }
  if (input.mode === "sfu") {
    return {
      tone: "ok",
      label: "Chiffré DTLS-SRTP jusqu'au serveur vocal",
      detail: `Liaison ${cipher} avec le SFU, qui déchiffre et réachemine les flux : ce n'est pas un chiffrement de bout en bout.`,
      peerToPeer: false,
    };
  }
  return {
    tone: "ok",
    label: "Chiffré DTLS-SRTP de pair à pair",
    detail: `Liaison ${cipher} directe avec chaque participant. Les clés sont négociées par la signalisation du serveur : comparez le code de vérification de session pour exclure une interception.`,
    peerToPeer: true,
  };
}

export function sessionCode(digest: Uint8Array): string {
  const groups: string[] = [];
  for (let offset = 0; offset + 4 <= digest.length && groups.length < 3; offset += 4) {
    const value =
      ((digest[offset] << 24) | (digest[offset + 1] << 16) | (digest[offset + 2] << 8) | digest[offset + 3]) >>> 0;
    groups.push(String(value % 100_000).padStart(5, "0"));
  }
  return groups.join(" ");
}

export async function sessionDigest(local: string, remote: string): Promise<Uint8Array> {
  const ordered = [local.toUpperCase(), remote.toUpperCase()].sort().join("|");
  const bytes = new TextEncoder().encode(`rcord-voice-session|${ordered}`);
  return new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
}

const EXPORTED_FIELDS: Readonly<Record<string, readonly string[]>> = {
  "inbound-rtp": [
    "kind",
    "packetsReceived",
    "packetsLost",
    "jitter",
    "bytesReceived",
    "framesDecoded",
    "framesDropped",
    "framesPerSecond",
    "frameWidth",
    "frameHeight",
    "concealedSamples",
    "totalSamplesReceived",
    "jitterBufferDelay",
    "jitterBufferEmittedCount",
  ],
  "outbound-rtp": [
    "kind",
    "packetsSent",
    "bytesSent",
    "retransmittedPacketsSent",
    "framesEncoded",
    "framesPerSecond",
    "frameWidth",
    "frameHeight",
    "qualityLimitationReason",
    "targetBitrate",
    "active",
  ],
  "remote-inbound-rtp": ["kind", "packetsLost", "fractionLost", "jitter", "roundTripTime", "roundTripTimeMeasurements"],
  "remote-outbound-rtp": ["kind", "packetsSent", "bytesSent", "roundTripTime"],
  "candidate-pair": [
    "state",
    "nominated",
    "currentRoundTripTime",
    "availableOutgoingBitrate",
    "bytesSent",
    "bytesReceived",
    "requestsSent",
    "responsesReceived",
  ],
  "local-candidate": ["candidateType", "protocol", "networkType", "relayProtocol"],
  "remote-candidate": ["candidateType", "protocol", "relayProtocol"],
  transport: ["dtlsState", "iceState", "srtpCipher", "dtlsCipher", "tlsVersion", "dtlsRole", "selectedCandidatePairChanges"],
  codec: ["mimeType", "clockRate", "channels"],
  "media-source": ["kind", "audioLevel", "width", "height", "framesPerSecond"],
};

function exportable(value: unknown): value is string | number | boolean {
  return (typeof value === "number" && Number.isFinite(value)) || typeof value === "boolean" || typeof value === "string";
}

export const DIAGNOSTICS_FORMAT = "rcord-voice-diagnostics";

export type DiagnosticsInput = {
  exportedAt: number;
  mode: "sfu" | "p2p" | null;
  transport: "pending" | "direct" | "relay";
  link: string | null;
  participants: number;
  relayedPeers: number;
  quality: { rttMs: number | null; lossPercent: number | null; jitterMs: number | null; level: string } | null;
  outboundLossPercent: number | null;
  latency: ReadonlyArray<{ at: number; ms: number }>;
  encryption: { label: string; detail: string };
  links: ReadonlyArray<{ sfu: boolean; state: string; stats: ReadonlyArray<Stat> }>;
};

function rounded(value: number | null): number | null {
  return value === null || !Number.isFinite(value) ? null : Math.round(value * 10) / 10;
}

export function diagnosticsDocument(input: DiagnosticsInput): Record<string, unknown> {
  return {
    format: DIAGNOSTICS_FORMAT,
    version: 1,
    exported_at: new Date(input.exportedAt).toISOString(),
    connection: {
      mode: input.mode,
      transport: input.transport,
      link: input.link,
      participants: input.participants,
      relayed_participants: input.relayedPeers,
    },
    quality:
      input.quality === null
        ? null
        : {
            rtt_ms: rounded(input.quality.rttMs),
            inbound_loss_percent: rounded(input.quality.lossPercent),
            outbound_loss_percent: rounded(input.outboundLossPercent),
            jitter_ms: rounded(input.quality.jitterMs),
            level: input.quality.level,
          },
    latency_ms: input.latency.map((sample) => ({
      seconds_ago: Math.max(0, Math.round((input.exportedAt - sample.at) / 1000)),
      ms: rounded(sample.ms),
    })),
    encryption: { label: input.encryption.label, detail: input.encryption.detail },
    links: input.links.map((link, index) => ({
      index: index + 1,
      role: link.sfu ? "sfu" : "peer",
      state: link.state,
      stats: anonymizedReport(link.stats),
    })),
  };
}

export function anonymizedReport(report: ReadonlyArray<Stat>): Record<string, unknown>[] {
  const kept: Record<string, unknown>[] = [];
  for (const stat of report) {
    const fields = typeof stat.type === "string" ? EXPORTED_FIELDS[stat.type] : undefined;
    if (fields === undefined) {
      continue;
    }
    const entry: Record<string, unknown> = { type: stat.type };
    for (const field of fields) {
      const value = stat[field];
      if (exportable(value)) {
        entry[field] = value;
      }
    }
    kept.push(entry);
  }
  return kept;
}
