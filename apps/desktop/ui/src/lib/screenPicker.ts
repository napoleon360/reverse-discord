import type { ShareProfile } from "./webrtc";

export type PickerResolution = "720p" | "1080p" | "1440p";

export type PickerFps = 30 | 60;

export type PickerTab = "applications" | "screens";

export type SourceKind = "screen" | "window";

export type SourceRef = { kind: SourceKind; id: string };

export type CaptureScreen = {
  id: string;
  name: string;
  width: number;
  height: number;
  primary: boolean;
  thumbnail_data_url: string | null;
};

export type CaptureWindow = {
  id: string;
  title: string;
  app_name: string;
  width: number;
  height: number;
  minimized: boolean;
  thumbnail_data_url: string | null;
};

export type CaptureSources = { screens: CaptureScreen[]; windows: CaptureWindow[] };

export type PickerCard = {
  kind: SourceKind;
  id: string;
  title: string;
  detail: string;
  thumbnail: string | null;
};

export type ShareChoice = {
  profile: ShareProfile;
  resolution: PickerResolution;
  fps: PickerFps;
  width: number;
  height: number;
  audio: boolean;
};

export type NativeRequest = {
  sourceKind: SourceKind;
  sourceId: string;
  width: number;
  height: number;
  fps: number;
  captureAudio: boolean;
};

export const PICKER_RESOLUTIONS: readonly PickerResolution[] = ["720p", "1080p", "1440p"];

export const PICKER_FPS: readonly PickerFps[] = [30, 60];

export const PICKER_TABS: readonly { id: PickerTab; label: string }[] = [
  { id: "applications", label: "Applications" },
  { id: "screens", label: "Écrans" },
];

const BOXES: Record<PickerResolution, { width: number; height: number }> = {
  "720p": { width: 1280, height: 720 },
  "1080p": { width: 1920, height: 1080 },
  "1440p": { width: 2560, height: 1440 },
};

export function fpsLabel(fps: PickerFps): string {
  return `${fps} FPS`;
}

export function assembleShareProfile(resolution: PickerResolution, fps: PickerFps, audio: boolean): ShareChoice {
  const profile: ShareProfile =
    resolution === "1440p" ? "1440p60" : resolution === "1080p" ? (fps === 60 ? "1080p60" : "1080p30") : fps === 60 ? "720p60" : "720p30";
  return { profile, resolution, fps, ...BOXES[resolution], audio };
}

export function pickerDefaults(profile: ShareProfile): { resolution: PickerResolution; fps: PickerFps } {
  const resolution = PICKER_RESOLUTIONS.find((entry) => profile.startsWith(entry)) ?? "720p";
  return { resolution, fps: profile.endsWith("60") ? 60 : 30 };
}

export function nativeRequest(choice: ShareChoice, source: SourceRef): NativeRequest {
  return {
    sourceKind: source.kind,
    sourceId: source.id,
    width: choice.width,
    height: choice.height,
    fps: choice.fps,
    captureAudio: choice.audio,
  };
}

export function pickerCards(sources: CaptureSources, tab: PickerTab): PickerCard[] {
  if (tab === "screens") {
    return sources.screens.map((screen) => ({
      kind: "screen",
      id: screen.id,
      title: screen.name,
      detail: screen.primary ? "Écran principal" : `${screen.width}×${screen.height}`,
      thumbnail: screen.thumbnail_data_url,
    }));
  }
  return sources.windows.map((window) => ({
    kind: "window",
    id: window.id,
    title: window.title,
    detail: [window.app_name || "Application", window.minimized ? "réduite" : `${window.width}×${window.height}`].join(" · "),
    thumbnail: window.thumbnail_data_url,
  }));
}

export function initialTab(sources: CaptureSources): PickerTab {
  return sources.windows.length > 0 ? "applications" : "screens";
}

export function sourceExists(sources: CaptureSources, source: SourceRef): boolean {
  return source.kind === "screen"
    ? sources.screens.some((screen) => screen.id === source.id)
    : sources.windows.some((window) => window.id === source.id);
}

export function keptSelection(sources: CaptureSources, tab: PickerTab, previous: SourceRef | null): SourceRef | null {
  if (previous !== null && sourceExists(sources, previous)) {
    return previous;
  }
  if (tab === "screens") {
    const primary = sources.screens.find((screen) => screen.primary) ?? sources.screens[0];
    return primary === undefined ? null : { kind: "screen", id: primary.id };
  }
  return null;
}

export function sameSource(left: SourceRef | null, right: SourceRef | null): boolean {
  return left !== null && right !== null && left.kind === right.kind && left.id === right.id;
}

export function readSources(value: unknown): CaptureSources {
  const entries = (list: unknown): Record<string, unknown>[] =>
    Array.isArray(list)
      ? list.filter((entry): entry is Record<string, unknown> => typeof entry === "object" && entry !== null)
      : [];
  const text = (entry: unknown): string => (typeof entry === "string" ? entry : "");
  const count = (entry: unknown): number => (typeof entry === "number" && Number.isFinite(entry) ? entry : 0);
  const image = (entry: unknown): string | null =>
    typeof entry === "string" && entry.startsWith("data:image/") ? entry : null;
  const record = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  return {
    screens: entries(record.screens)
      .filter((entry) => text(entry.id) !== "")
      .map((entry) => ({
        id: text(entry.id),
        name: text(entry.name),
        width: count(entry.width),
        height: count(entry.height),
        primary: entry.primary === true,
        thumbnail_data_url: image(entry.thumbnail_data_url),
      })),
    windows: entries(record.windows)
      .filter((entry) => text(entry.id) !== "")
      .map((entry) => ({
        id: text(entry.id),
        title: text(entry.title),
        app_name: text(entry.app_name),
        width: count(entry.width),
        height: count(entry.height),
        minimized: entry.minimized === true,
        thumbnail_data_url: image(entry.thumbnail_data_url),
      })),
  };
}
