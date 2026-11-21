import type { AudioPrefs, UiSoundGroup } from "./audioPrefs";
import { playCue } from "./notify";
import type { ChimeNote } from "./notify";

export type UiSound = "join" | "leave" | "mute" | "unmute" | "deafen" | "undeafen";

type Cue = { group: UiSoundGroup; notes: readonly ChimeNote[] };

const CUE_PEAK = 0.06;

const CUES: Readonly<Record<UiSound, Cue>> = {
  join: {
    group: "voice",
    notes: [
      { frequency: 523.25, start: 0, duration: 0.11 },
      { frequency: 783.99, start: 0.09, duration: 0.18 },
    ],
  },
  leave: {
    group: "voice",
    notes: [
      { frequency: 783.99, start: 0, duration: 0.11 },
      { frequency: 523.25, start: 0.09, duration: 0.2 },
    ],
  },
  mute: {
    group: "mute",
    notes: [
      { frequency: 440, start: 0, duration: 0.07 },
      { frequency: 329.63, start: 0.06, duration: 0.1 },
    ],
  },
  unmute: {
    group: "mute",
    notes: [
      { frequency: 329.63, start: 0, duration: 0.07 },
      { frequency: 440, start: 0.06, duration: 0.1 },
    ],
  },
  deafen: {
    group: "deafen",
    notes: [
      { frequency: 392, start: 0, duration: 0.08 },
      { frequency: 293.66, start: 0.07, duration: 0.08 },
      { frequency: 220, start: 0.14, duration: 0.14 },
    ],
  },
  undeafen: {
    group: "deafen",
    notes: [
      { frequency: 220, start: 0, duration: 0.08 },
      { frequency: 293.66, start: 0.07, duration: 0.08 },
      { frequency: 392, start: 0.14, duration: 0.14 },
    ],
  },
};

export function playUiSound(sound: UiSound, prefs: AudioPrefs, quiet: boolean): boolean {
  const cue = CUES[sound];
  if (quiet || !prefs.sounds[cue.group]) {
    return false;
  }
  return playCue(cue.notes, CUE_PEAK);
}
