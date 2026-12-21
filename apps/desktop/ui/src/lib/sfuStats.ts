import type { CodecUpdate, Id, SfuLimits, StreamQuality, VideoCodecName, VideoSource } from "./api";

export type SfuLayer = "low" | "mid" | "high";

export type SfuWatching = {
  userId: string;
  source: VideoSource;
  quality: StreamQuality | null;
  layer: SfuLayer | null;
  codec: VideoCodecName | null;
};

export type SfuPublishing = {
  source: VideoSource;
  codec: VideoCodecName | null;
  layers: SfuLayer[];
  layerKbps: number[];
  audience: number[];
  capped: SfuLayer[];
};

export type SfuStats = {
  downlinkKbps: number | null;
  lossPermille: number | null;
  budgetKbps: number | null;
  watching: SfuWatching[];
  publishing: SfuPublishing[];
};

const CODECS: readonly VideoCodecName[] = ["av1", "vp9", "h265", "h264", "vp8"];
const LAYERS: readonly SfuLayer[] = ["low", "mid", "high"];
const SOURCES: readonly VideoSource[] = ["screen", "camera"];

function record(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
}

function list(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

function count(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : null;
}

function codecOf(value: unknown): VideoCodecName | null {
  return CODECS.find((codec) => codec === value) ?? null;
}

function layerOf(value: unknown): SfuLayer | null {
  return LAYERS.find((layer) => layer === value) ?? null;
}

function isId(value: unknown): value is Id {
  return typeof value === "string" && /^\d{1,20}$/.test(value);
}

function sourceOf(value: unknown): VideoSource | null {
  return SOURCES.find((source) => source === value) ?? null;
}

export function readCodecUpdates(value: unknown): CodecUpdate[] {
  return list(value).flatMap((entry) => {
    const parsed = record(entry);
    const codec = codecOf(parsed.codec);
    const source = sourceOf(parsed.source);
    return codec !== null && source !== null && isId(parsed.channel_id)
      ? [{ channel_id: parsed.channel_id, source, codec }]
      : [];
  });
}

export function readLimits(value: unknown): SfuLimits {
  const parsed = record(value);
  return { layer_kbps: count(parsed.layer_kbps), egress_kbps: count(parsed.egress_kbps) };
}

export function readSfuStats(value: unknown): SfuStats {
  const parsed = record(value);
  const qualities: readonly StreamQuality[] = [
    "auto",
    "high",
    "medium",
    "data_saver",
    "720p30",
    "1080p30",
    "720p60",
    "1080p60",
    "1440p30",
    "1440p60",
    "2160p30",
    "2160p60",
  ];
  return {
    downlinkKbps: count(parsed.downlink_kbps),
    lossPermille: count(parsed.loss_permille),
    budgetKbps: count(parsed.budget_kbps),
    watching: list(parsed.watching).flatMap((entry) => {
      const watched = record(entry);
      const source = sourceOf(watched.source);
      if (source === null || typeof watched.user_id !== "string") {
        return [];
      }
      return [
        {
          userId: watched.user_id,
          source,
          quality: qualities.find((quality) => quality === watched.quality) ?? null,
          layer: layerOf(watched.layer),
          codec: codecOf(watched.codec),
        },
      ];
    }),
    publishing: list(parsed.publishing).flatMap((entry) => {
      const published = record(entry);
      const source = sourceOf(published.source);
      if (source === null || published.track === "audio") {
        return [];
      }
      return [
        {
          source,
          codec: codecOf(published.codec),
          layers: list(published.layers).flatMap((layer) => layerOf(layer) ?? []),
          layerKbps: list(published.layer_kbps).flatMap((kbps) => count(kbps) ?? []),
          audience: list(published.audience).flatMap((viewers) => count(viewers) ?? []),
          capped: list(published.capped).flatMap((layer) => layerOf(layer) ?? []),
        },
      ];
    }),
  };
}

