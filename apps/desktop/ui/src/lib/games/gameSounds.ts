import { get, writable } from "svelte/store";

export type GameSound =
  | "drop"
  | "move"
  | "capture"
  | "castle"
  | "check"
  | "promote"
  | "premove"
  | "illegal"
  | "start"
  | "win"
  | "loss"
  | "draw"
  | "low"
  | "deal"
  | "chips"
  | "knock"
  | "fold"
  | "turn";

type Note = { at: number; length: number; from: number; to: number; wave: OscillatorType; gain: number };

const MUTED_KEY = "rcord.games.muted";

const SCORES: Record<GameSound, Note[]> = {
  drop: [
    { at: 0, length: 0.11, from: 220, to: 110, wave: "sine", gain: 0.32 },
    { at: 0.09, length: 0.06, from: 150, to: 120, wave: "sine", gain: 0.12 },
  ],
  move: [{ at: 0, length: 0.05, from: 640, to: 420, wave: "triangle", gain: 0.22 }],
  capture: [
    { at: 0, length: 0.05, from: 520, to: 300, wave: "triangle", gain: 0.26 },
    { at: 0.045, length: 0.06, from: 360, to: 200, wave: "triangle", gain: 0.24 },
  ],
  castle: [
    { at: 0, length: 0.05, from: 640, to: 420, wave: "triangle", gain: 0.2 },
    { at: 0.08, length: 0.05, from: 560, to: 380, wave: "triangle", gain: 0.2 },
  ],
  check: [{ at: 0, length: 0.12, from: 880, to: 880, wave: "sine", gain: 0.2 }],
  promote: [
    { at: 0, length: 0.07, from: 523, to: 523, wave: "sine", gain: 0.18 },
    { at: 0.07, length: 0.07, from: 659, to: 659, wave: "sine", gain: 0.18 },
    { at: 0.14, length: 0.1, from: 784, to: 784, wave: "sine", gain: 0.18 },
  ],
  premove: [{ at: 0, length: 0.04, from: 980, to: 760, wave: "triangle", gain: 0.12 }],
  illegal: [{ at: 0, length: 0.09, from: 150, to: 130, wave: "square", gain: 0.06 }],
  start: [
    { at: 0, length: 0.09, from: 392, to: 392, wave: "sine", gain: 0.16 },
    { at: 0.1, length: 0.12, from: 587, to: 587, wave: "sine", gain: 0.16 },
  ],
  win: [
    { at: 0, length: 0.1, from: 523, to: 523, wave: "sine", gain: 0.18 },
    { at: 0.1, length: 0.1, from: 659, to: 659, wave: "sine", gain: 0.18 },
    { at: 0.2, length: 0.1, from: 784, to: 784, wave: "sine", gain: 0.18 },
    { at: 0.3, length: 0.22, from: 1047, to: 1047, wave: "sine", gain: 0.18 },
  ],
  loss: [
    { at: 0, length: 0.14, from: 440, to: 440, wave: "sine", gain: 0.16 },
    { at: 0.15, length: 0.22, from: 330, to: 300, wave: "sine", gain: 0.16 },
  ],
  draw: [
    { at: 0, length: 0.14, from: 494, to: 494, wave: "sine", gain: 0.15 },
    { at: 0.15, length: 0.18, from: 494, to: 494, wave: "sine", gain: 0.12 },
  ],
  low: [{ at: 0, length: 0.06, from: 1200, to: 1200, wave: "square", gain: 0.05 }],
  deal: [
    { at: 0, length: 0.035, from: 2400, to: 1400, wave: "triangle", gain: 0.08 },
    { at: 0.07, length: 0.035, from: 2400, to: 1400, wave: "triangle", gain: 0.08 },
  ],
  chips: [
    { at: 0, length: 0.03, from: 3200, to: 2600, wave: "triangle", gain: 0.1 },
    { at: 0.04, length: 0.03, from: 2900, to: 2300, wave: "triangle", gain: 0.09 },
    { at: 0.08, length: 0.04, from: 3400, to: 2500, wave: "triangle", gain: 0.08 },
  ],
  knock: [
    { at: 0, length: 0.05, from: 180, to: 120, wave: "sine", gain: 0.3 },
    { at: 0.11, length: 0.05, from: 180, to: 120, wave: "sine", gain: 0.3 },
  ],
  fold: [{ at: 0, length: 0.08, from: 900, to: 300, wave: "triangle", gain: 0.07 }],
  turn: [
    { at: 0, length: 0.08, from: 660, to: 660, wave: "sine", gain: 0.14 },
    { at: 0.09, length: 0.11, from: 880, to: 880, wave: "sine", gain: 0.14 },
  ],
};

function readMuted(): boolean {
  try {
    return typeof localStorage !== "undefined" && localStorage.getItem(MUTED_KEY) === "1";
  } catch {
    return false;
  }
}

export const gameMuted = writable<boolean>(readMuted());

export function setGameMuted(muted: boolean): void {
  gameMuted.set(muted);
  try {
    localStorage.setItem(MUTED_KEY, muted ? "1" : "0");
  } catch {
    return;
  }
}

let context: AudioContext | null = null;

export function unlockGameAudio(): void {
  if (typeof AudioContext === "undefined") {
    return;
  }
  if (context === null) {
    context = new AudioContext();
  }
  if (context.state === "suspended") {
    void context.resume().catch(() => undefined);
  }
}

export function soundScore(sound: GameSound): readonly Note[] {
  return SCORES[sound];
}

export function playGameSound(sound: GameSound): void {
  if (get(gameMuted) || context === null || context.state !== "running") {
    return;
  }
  const audio = context;
  const start = audio.currentTime + 0.005;
  for (const note of SCORES[sound]) {
    const oscillator = audio.createOscillator();
    const envelope = audio.createGain();
    oscillator.type = note.wave;
    oscillator.frequency.setValueAtTime(note.from, start + note.at);
    oscillator.frequency.exponentialRampToValueAtTime(Math.max(1, note.to), start + note.at + note.length);
    envelope.gain.setValueAtTime(0.0001, start + note.at);
    envelope.gain.exponentialRampToValueAtTime(note.gain, start + note.at + 0.008);
    envelope.gain.exponentialRampToValueAtTime(0.0001, start + note.at + note.length);
    oscillator.connect(envelope);
    envelope.connect(audio.destination);
    oscillator.start(start + note.at);
    oscillator.stop(start + note.at + note.length + 0.02);
  }
}

export function chessSound(san: string): GameSound {
  if (san.includes("#") || san.includes("+")) {
    return "check";
  }
  if (san.includes("=")) {
    return "promote";
  }
  if (san.startsWith("O-O")) {
    return "castle";
  }
  return san.includes("x") ? "capture" : "move";
}
