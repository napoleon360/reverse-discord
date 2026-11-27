import type { AudioPrefsPatch, InputProfile } from "./audioPrefs";
import type { PeerStatus, QualityLevel, VoiceMode, VoiceTransport } from "./webrtc";

export type VoicePopover = "none" | "connection" | "audio" | "screen" | "activities" | "soundboard";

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

export type Sparkline = { line: string; area: string; points: { x: number; y: number }[]; ceiling: number };

export const POPOVER_GAP = 8;
export const POPOVER_MARGIN = 8;
export const POPOVER_MIN_WIDTH = 240;
export const COMPACT_MAX_HEIGHT = 300;
export const COMPACT_VIEWPORT_SHARE = 0.45;
export const LARGE_MAX_HEIGHT = 560;
export const PING_HISTORY = 30;
export const PING_FLOOR_MS = 50;
export const PING_STEP_MS = 25;

export const POPOVER_WIDTHS: Readonly<Record<OpenPopover, number>> = {
  connection: 280,
  audio: 288,
  screen: 340,
  activities: 320,
  soundboard: 384,
};

export const COMPACT_POPOVERS: readonly OpenPopover[] = ["connection", "audio"];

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

export function overlaps(first: Box, second: Box): boolean {
  return first.left < second.right && second.left < first.right && first.top < second.bottom && second.top < first.bottom;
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

export function pushSample(history: readonly number[], value: number | null, limit = PING_HISTORY): number[] {
  if (value === null || !Number.isFinite(value) || value < 0) {
    return [...history];
  }
  return [...history, value].slice(-limit);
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

export function sparkline(history: readonly number[], width: number, height: number, inset = 2): Sparkline {
  const ceiling = pingCeiling(pingSummary(history).peak);
  if (history.length === 0) {
    return { line: "", area: "", points: [], ceiling };
  }
  const span = Math.max(1, PING_HISTORY - 1);
  const start = PING_HISTORY - history.length;
  const usable = height - 2 * inset;
  const points = history.map((value, index) => ({
    x: Math.round(((start + index) / span) * width * 10) / 10,
    y: Math.round((inset + usable - (Math.min(value, ceiling) / ceiling) * usable) * 10) / 10,
  }));
  const line = points.map((point, index) => `${index === 0 ? "M" : "L"}${rounded(point.x)} ${rounded(point.y)}`).join(" ");
  const first = points[0];
  const last = points[points.length - 1];
  const area = `${line} L${rounded(last.x)} ${rounded(height)} L${rounded(first.x)} ${rounded(height)} Z`;
  return { line, area, points, ceiling };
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
