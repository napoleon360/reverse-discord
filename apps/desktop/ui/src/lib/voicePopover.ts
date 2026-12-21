import type { AudioPrefsPatch, InputProfile } from "./audioPrefs";
import type { PeerStatus, QualityLevel, VoiceMode, VoiceTransport } from "./webrtc";

export type VoicePopover = "none" | "connection" | "audio" | "camera" | "screen" | "activities" | "soundboard";

export type OpenPopover = Exclude<VoicePopover, "none">;

export type Box = { left: number; top: number; right: number; bottom: number };

export type Viewport = { width: number; height: number };

export type PopoverFrame = {
  left: number;
  bottom: number;
  width: number;
  maxHeight: number;
  side: "beside" | "above";
};

export type SignalTone = "ok" | "pending" | "bad";

export type Signal = { bars: 1 | 2 | 3; tone: SignalTone };

export type VoiceStatus = { label: string; tone: SignalTone };

export type StatusInput = {
  connected: boolean;
  reconnecting: boolean;
  transport: VoiceTransport;
  mode: VoiceMode | null;
  link: PeerStatus | null;
};

export type PingSummary = { last: number | null; average: number | null; peak: number | null };

export type PingSample = { at: number; ms: number };

export type ChartPoint = { x: number; y: number; at: number; ms: number };

export type ChartTick = { position: number; label: string };

export type LatencyChart = {
  line: string;
  area: string;
  points: ChartPoint[];
  ceiling: number;
  yTicks: ChartTick[];
  xTicks: ChartTick[];
};

export const POPOVER_GAP = 8;
export const POPOVER_MARGIN = 8;
export const POPOVER_MIN_WIDTH = 240;
export const COMPACT_MAX_HEIGHT = 300;
export const COMPACT_VIEWPORT_SHARE = 0.45;
export const LARGE_MAX_HEIGHT = 560;
export const PING_HISTORY = 30;
export const PING_WINDOW_MS = 60_000;
export const PING_AXIS_STEP_MS = 15_000;
export const PING_FLOOR_MS = 50;
export const PING_STEP_MS = 25;

export const POPOVER_WIDTHS: Readonly<Record<OpenPopover, number>> = {
  connection: 340,
  audio: 288,
  camera: 288,
  screen: 340,
  activities: 320,
  soundboard: 384,
};

export const COMPACT_POPOVERS: readonly OpenPopover[] = ["audio", "camera"];

export function nextPopover(current: VoicePopover, wanted: VoicePopover): VoicePopover {
  return wanted === current ? "none" : wanted;
}

export function isCompact(kind: OpenPopover): boolean {
  return COMPACT_POPOVERS.includes(kind);
}

function clamp(value: number, low: number, high: number): number {
  return Math.min(Math.max(value, low), Math.max(low, high));
}

function heightCap(kind: OpenPopover, viewport: Viewport): number {
  return isCompact(kind)
    ? Math.min(COMPACT_MAX_HEIGHT, Math.floor(viewport.height * COMPACT_VIEWPORT_SHARE))
    : LARGE_MAX_HEIGHT;
}

export function popoverFrame(
  kind: OpenPopover,
  dock: Box,
  columnRight: number | null,
  viewport: Viewport,
): PopoverFrame {
  const wanted = POPOVER_WIDTHS[kind];
  const cap = heightCap(kind, viewport);
  if (columnRight !== null) {
    const left = columnRight + POPOVER_GAP;
    const room = viewport.width - left - POPOVER_MARGIN;
    if (room >= POPOVER_MIN_WIDTH) {
      const bottom = Math.max(POPOVER_MARGIN, viewport.height - dock.bottom);
      return {
        left,
        bottom,
        width: Math.min(wanted, room),
        maxHeight: Math.max(0, Math.min(cap, viewport.height - bottom - POPOVER_MARGIN)),
        side: "beside",
      };
    }
  }
  const width = Math.min(wanted, viewport.width - 2 * POPOVER_MARGIN);
  return {
    left: clamp(dock.left, POPOVER_MARGIN, viewport.width - width - POPOVER_MARGIN),
    bottom: Math.max(POPOVER_MARGIN, viewport.height - dock.top + POPOVER_GAP),
    width,
    maxHeight: Math.max(0, Math.min(cap, dock.top - POPOVER_GAP - POPOVER_MARGIN)),
    side: "above",
  };
}

export function voiceStatus(input: StatusInput): VoiceStatus {
  const waiting = input.reconnecting ? "Reconnexion…" : "Connexion…";
  if (!input.connected || input.transport === "pending") {
    return { label: waiting, tone: "pending" };
  }
  if (input.transport !== "relay" && input.mode === "sfu") {
    if (input.link === "failed") {
      return { label: "Liaison interrompue", tone: "bad" };
    }
    if (input.link === "connecting") {
      return { label: waiting, tone: "pending" };
    }
  }
  return { label: "Voix connectée", tone: "ok" };
}

export function signalOf(status: SignalTone, level: QualityLevel | null): Signal {
  if (status === "bad") {
    return { bars: 1, tone: "bad" };
  }
  if (status === "pending") {
    return { bars: 2, tone: "pending" };
  }
  if (level === "poor") {
    return { bars: 1, tone: "bad" };
  }
  if (level === "fair") {
    return { bars: 2, tone: "pending" };
  }
  return { bars: 3, tone: "ok" };
}

export function pushPing(
  history: readonly PingSample[],
  value: number | null,
  at: number,
  limit = PING_HISTORY,
): PingSample[] {
  if (value === null || !Number.isFinite(value) || value < 0 || !Number.isFinite(at)) {
    return [...history];
  }
  return [...history.filter((sample) => sample.at < at && at - sample.at <= PING_WINDOW_MS), { at, ms: value }].slice(-limit);
}

export function pingTooltip(connected: boolean, relayed: boolean, rttMs: number | null): string {
  if (!connected) {
    return "Connexion en cours";
  }
  if (rttMs !== null && Number.isFinite(rttMs)) {
    return `${Math.round(rttMs)} ms`;
  }
  return relayed ? "Latence indisponible par le relais" : "Latence en cours de mesure";
}

function hostOf(baseUrl: string): string {
  try {
    return new URL(baseUrl).host;
  } catch {
    return baseUrl;
  }
}

export function voiceNode(
  mode: VoiceMode | null,
  transport: VoiceTransport,
  endpoint: string | null,
  baseUrl: string,
): { kind: "sfu" | "p2p" | "relais" | null; host: string; label: string } {
  const server = hostOf(baseUrl);
  if (transport === "relay") {
    return { kind: "relais", host: server, label: `relais · ${server}` };
  }
  if (mode === "sfu") {
    const host = endpoint ?? server;
    return { kind: "sfu", host, label: `sfu · ${host}` };
  }
  if (mode === "p2p") {
    return { kind: "p2p", host: server, label: `p2p · signalisation par ${server}` };
  }
  return { kind: null, host: server, label: server };
}

export function pingSummary(history: readonly number[]): PingSummary {
  if (history.length === 0) {
    return { last: null, average: null, peak: null };
  }
  const total = history.reduce((sum, value) => sum + value, 0);
  return {
    last: history[history.length - 1],
    average: total / history.length,
    peak: Math.max(...history),
  };
}

export function pingCeiling(peak: number | null): number {
  if (peak === null || peak <= PING_FLOOR_MS) {
    return PING_FLOOR_MS;
  }
  return Math.ceil(peak / PING_STEP_MS) * PING_STEP_MS;
}

function rounded(value: number): string {
  return String(Math.round(value * 10) / 10);
}

function secondsAgo(ms: number): string {
  const seconds = Math.round(ms / 1000);
  return seconds === 0 ? "maintenant" : `-${seconds} s`;
}

export function latencyChart(
  samples: readonly PingSample[],
  now: number,
  width: number,
  height: number,
  inset = 2,
): LatencyChart {
  const kept = samples.filter((sample) => now - sample.at <= PING_WINDOW_MS && sample.at <= now);
  const ceiling = pingCeiling(pingSummary(kept.map((sample) => sample.ms)).peak);
  const usable = Math.max(height - 2 * inset, 1);
  const yOf = (ms: number): number => Math.round((inset + usable - (Math.min(ms, ceiling) / ceiling) * usable) * 10) / 10;
  const xOf = (at: number): number =>
    Math.round(Math.min(Math.max(1 - (now - at) / PING_WINDOW_MS, 0), 1) * width * 10) / 10;
  const yTicks = [ceiling, ceiling / 2, 0].map((ms) => ({ position: yOf(ms), label: `${Math.round(ms)} ms` }));
  const xTicks: ChartTick[] = [];
  for (let ago = PING_WINDOW_MS; ago >= 0; ago -= PING_AXIS_STEP_MS) {
    xTicks.push({ position: xOf(now - ago), label: secondsAgo(ago) });
  }
  if (kept.length === 0) {
    return { line: "", area: "", points: [], ceiling, yTicks, xTicks };
  }
  const points = kept.map((sample) => ({ x: xOf(sample.at), y: yOf(sample.ms), at: sample.at, ms: sample.ms }));
  const line = points.map((point, index) => `${index === 0 ? "M" : "L"}${rounded(point.x)} ${rounded(point.y)}`).join(" ");
  const first = points[0];
  const last = points[points.length - 1];
  const area = `${line} L${rounded(last.x)} ${rounded(height)} L${rounded(first.x)} ${rounded(height)} Z`;
  return { line, area, points, ceiling, yTicks, xTicks };
}

export function nearestPoint(points: readonly { x: number }[], x: number): number | null {
  if (points.length === 0) {
    return null;
  }
  let best = 0;
  for (let index = 1; index < points.length; index += 1) {
    if (Math.abs(points[index].x - x) < Math.abs(points[best].x - x)) {
      best = index;
    }
  }
  return best;
}

export function noisePatch(profile: InputProfile, enabled: boolean): AudioPrefsPatch {
  return profile === "custom" ? { noiseSuppression: enabled } : { inputProfile: "custom", noiseSuppression: enabled };
}

export function placeLabel(channel: string | null, guild: string | null, privateCall: boolean): string {
  if (privateCall) {
    return `Appel privé / ${channel ?? "Appel"}`;
  }
  const name = channel ?? "Salon vocal";
  return guild === null ? name : `${name} / ${guild}`;
}
