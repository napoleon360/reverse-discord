import { derived } from "svelte/store";
import { COMMON_GAME_SOUNDS, GAME_SOUNDS } from "../audio/soundCatalog";
import type { GameKind, SoundId } from "../audio/soundCatalog";
import { playSound, preloadSounds, unlockAudio } from "../audio/soundEngine";
import { app, soundLevel } from "../store";
import { setSoundFx } from "../sharedActions";

export { chessSound } from "./chessSound";

export const gameMuted = derived(app, (state) => !state.soundfx.categories.games.enabled);

export function setGameMuted(muted: boolean): void {
  setSoundFx({ categories: { games: { enabled: !muted } } });
}

export function unlockGameAudio(): void {
  unlockAudio();
}

export function preloadGame(kind: GameKind): void {
  preloadSounds([...COMMON_GAME_SOUNDS, ...GAME_SOUNDS[kind]]);
}

export function playGameSound(id: SoundId): boolean {
  return playSound(id, soundLevel(id));
}

export const TICK_FROM_MS = 4_000;
let lastTick = "";

export function countdownTick(scope: string, leftMs: number | null): void {
  if (leftMs === null || leftMs <= 0 || leftMs > TICK_FROM_MS) {
    return;
  }
  const key = `${scope}:${Math.ceil(leftMs / 1000)}`;
  if (key !== lastTick) {
    lastTick = key;
    playGameSound("game.countdown_tick");
  }
}

export function preloadActivity(activityId: string): void {
  const kind = activityId.startsWith("rcord:") ? activityId.slice("rcord:".length) : "";
  if (Object.prototype.hasOwnProperty.call(GAME_SOUNDS, kind)) {
    preloadGame(kind as GameKind);
  }
}
