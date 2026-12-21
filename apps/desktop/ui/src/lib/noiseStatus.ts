import { writable } from "svelte/store";
import type { Readable } from "svelte/store";

export type NoiseEngineState = "rnnoise" | "spectral";

export type NoisePhase = "idle" | "loading" | "active" | "fallback";

export type NoiseState = {
  engine: NoiseEngineState | null;
  phase: NoisePhase;
  latencyMs: number | null;
  voice: number;
  notice: string | null;
};

export const SPECTRAL_LATENCY_SAMPLES = 512;

export const IDLE_NOISE: NoiseState = { engine: null, phase: "idle", latencyMs: null, voice: 0, notice: null };

export class NoiseTracker {
  private serial = 0;
  private readonly sessions = new Map<number, NoiseState>();
  private readonly state = writable<NoiseState>(IDLE_NOISE);
  readonly store: Readable<NoiseState> = { subscribe: this.state.subscribe };
  private value: NoiseState = IDLE_NOISE;

  private publish(): void {
    let latest = 0;
    for (const id of this.sessions.keys()) {
      latest = Math.max(latest, id);
    }
    const next = this.sessions.get(latest) ?? IDLE_NOISE;
    if (next !== this.value) {
      this.value = next;
      this.state.set(next);
    }
  }

  private patch(id: number, change: (current: NoiseState) => NoiseState): void {
    const current = this.sessions.get(id);
    if (current !== undefined) {
      this.sessions.set(id, change(current));
      this.publish();
    }
  }

  current(): NoiseState {
    return this.value;
  }

  live(): number {
    return this.sessions.size;
  }

  begin(engine: NoiseEngineState): number {
    this.serial += 1;
    this.sessions.set(this.serial, { engine, phase: "loading", latencyMs: null, voice: 0, notice: null });
    this.publish();
    return this.serial;
  }

  ready(id: number, latencyMs: number): void {
    this.patch(id, (current) => ({
      ...current,
      phase: "active",
      latencyMs: Math.round(latencyMs * 10) / 10,
      notice: null,
    }));
  }

  fallback(id: number, notice: string, rate: number): void {
    this.patch(id, () => ({
      engine: "spectral",
      phase: "fallback",
      latencyMs: Math.round(((SPECTRAL_LATENCY_SAMPLES * 1000) / rate) * 10) / 10,
      voice: 0,
      notice,
    }));
  }

  voice(id: number, value: number): void {
    const current = this.sessions.get(id);
    if (current === undefined || current.phase !== "active") {
      return;
    }
    const voice = Math.min(1, Math.max(0, value));
    if (Math.abs(voice - current.voice) >= 0.02) {
      this.patch(id, (state) => ({ ...state, voice }));
    }
  }

  end(id: number): void {
    if (this.sessions.delete(id)) {
      this.publish();
    }
  }
}

export const noiseTracker = new NoiseTracker();

export const noiseStatus: Readable<NoiseState> = noiseTracker.store;
