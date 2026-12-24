import type { Id } from "../api";
import type { MomentPause, MomentSensitivity } from "../activityPrefs";

export type MomentKind = "voices" | "laughter" | "burst";

export type Moment = { kind: MomentKind; at: number };

type Rules = { voices: number; togetherMs: number; laughs: number; rise: number };

type Speaker = { floor: number; loudMs: number; recent: { at: number; level: number }[]; peaks: number[]; up: boolean };

export const SPEECH_LEVEL = 0.012;
export const MOMENT_TAIL_MS = 4_000;
const WINDOW_MS = 2_500;
const FORGET_MS = 1_200;
const LAUGH_GAP_MIN_MS = 110;
const LAUGH_GAP_MAX_MS = 420;
const FLOOR_LEARNING_MS = 4_000;
const RULES: Readonly<Record<MomentSensitivity, Rules>> = {
  low: { voices: 4, togetherMs: 2_000, laughs: 7, rise: 5 },
  medium: { voices: 3, togetherMs: 1_500, laughs: 6, rise: 3.5 },
  high: { voices: 2, togetherMs: 1_200, laughs: 5, rise: 2.5 },
};

export const MOMENT_TEXTS: Readonly<Record<MomentKind, string>> = {
  voices: "Plusieurs personnes ont parlé en même temps.",
  laughter: "Des rires ont été repérés.",
  burst: "Une voix est montée d'un coup.",
};

export function loudness(samples: ArrayLike<number>): number {
  if (samples.length === 0) {
    return 0;
  }
  let sum = 0;
  for (let index = 0; index < samples.length; index += 1) {
    const value = samples[index] ?? 0;
    sum += value * value;
  }
  return Math.sqrt(sum / samples.length);
}

export class MomentDetector {
  private readonly rules: Rules;
  private readonly pauseMs: number;
  private readonly speakers = new Map<Id, Speaker>();
  private togetherSince: number | null = null;
  private quietUntil = 0;

  constructor(sensitivity: MomentSensitivity, pause: MomentPause) {
    this.rules = RULES[sensitivity];
    this.pauseMs = pause * 1_000;
  }

  forget(userId: Id): void {
    this.speakers.delete(userId);
    this.togetherSince = null;
  }

  retain(allowed: ReadonlySet<Id>): void {
    for (const userId of [...this.speakers.keys()]) {
      if (!allowed.has(userId)) {
        this.forget(userId);
      }
    }
  }

  hear(userId: Id, at: number, level: number): Moment | null {
    const speaker = this.speakers.get(userId) ?? { floor: 0, loudMs: 0, recent: [], peaks: [], up: false };
    this.speakers.set(userId, speaker);
    const previous = speaker.recent[speaker.recent.length - 1];
    const elapsed = previous === undefined ? 0 : Math.min(200, Math.max(0, at - previous.at));
    speaker.recent.push({ at, level });
    speaker.recent = speaker.recent.filter((entry) => at - entry.at <= WINDOW_MS);
    const kind = this.together(at) ? "voices" : this.laughs(speaker, at, level) ? "laughter" : this.bursts(speaker, level) ? "burst" : null;
    if (level > SPEECH_LEVEL) {
      const weight = Math.min(1, elapsed / FLOOR_LEARNING_MS);
      speaker.floor = speaker.loudMs === 0 ? level : speaker.floor + (level - speaker.floor) * weight;
      speaker.loudMs += elapsed;
    }
    if (kind === null || at < this.quietUntil) {
      return null;
    }
    this.quietUntil = at + this.pauseMs;
    this.togetherSince = null;
    speaker.peaks = [];
    return { kind, at };
  }

  private together(at: number): boolean {
    let voices = 0;
    for (const speaker of this.speakers.values()) {
      if (speaker.recent.some((entry) => at - entry.at <= 400 && entry.level > SPEECH_LEVEL)) {
        voices += 1;
      }
    }
    if (voices < this.rules.voices) {
      this.togetherSince = null;
      return false;
    }
    this.togetherSince ??= at;
    return at - this.togetherSince >= this.rules.togetherMs;
  }

  private laughs(speaker: Speaker, at: number, level: number): boolean {
    const around = speaker.recent.filter((entry) => at - entry.at <= FORGET_MS);
    const top = around.reduce((highest, entry) => Math.max(highest, entry.level), 0);
    if (top < SPEECH_LEVEL * 2) {
      speaker.up = false;
      return false;
    }
    if (!speaker.up && level > top * 0.6) {
      speaker.up = true;
      const last = speaker.peaks[speaker.peaks.length - 1];
      const gap = last === undefined ? 0 : at - last;
      const regular = gap >= LAUGH_GAP_MIN_MS && gap <= LAUGH_GAP_MAX_MS;
      speaker.peaks = regular ? [...speaker.peaks, at] : [at];
    } else if (speaker.up && level < top * 0.3) {
      speaker.up = false;
    }
    return speaker.peaks.length >= this.rules.laughs;
  }

  private bursts(speaker: Speaker, level: number): boolean {
    return speaker.loudMs >= FLOOR_LEARNING_MS && level > SPEECH_LEVEL * 4 && level > speaker.floor * this.rules.rise;
  }
}
