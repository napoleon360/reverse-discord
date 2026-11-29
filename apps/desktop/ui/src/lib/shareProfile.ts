import type { ShareProfile } from "./webrtc";

export const SHARE_PROFILES: readonly ShareProfile[] = ["720p30", "1080p30", "720p60", "1080p60", "1440p60"];

export type PickerResolution = "720p" | "1080p" | "1440p";

export type PickerFps = 30 | 60;

export type ShareChoice = {
  profile: ShareProfile;
  resolution: PickerResolution;
  fps: PickerFps;
  width: number;
  height: number;
  audio: boolean;
};

const RESOLUTIONS: readonly PickerResolution[] = ["720p", "1080p", "1440p"];

const BOXES: Record<PickerResolution, { width: number; height: number }> = {
  "720p": { width: 1280, height: 720 },
  "1080p": { width: 1920, height: 1080 },
  "1440p": { width: 2560, height: 1440 },
};

export function assembleShareProfile(resolution: PickerResolution, fps: PickerFps, audio: boolean): ShareChoice {
  const profile: ShareProfile =
    resolution === "1440p" ? "1440p60" : resolution === "1080p" ? (fps === 60 ? "1080p60" : "1080p30") : fps === 60 ? "720p60" : "720p30";
  return { profile, resolution, fps, ...BOXES[resolution], audio };
}

export function pickerDefaults(profile: ShareProfile): { resolution: PickerResolution; fps: PickerFps } {
  const resolution = RESOLUTIONS.find((entry) => profile.startsWith(entry)) ?? "720p";
  return { resolution, fps: profile.endsWith("60") ? 60 : 30 };
}
