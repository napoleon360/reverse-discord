export type EntranceGate = {
  enabled: boolean;
  connected: boolean;
  sameChannel: boolean;
  deafened: boolean;
  ignored: boolean;
};

export type EntranceCue = { builtin: string | null; soundId: string | null; guildId: string | null };

const DEFAULT_ENTRANCE_VOLUME = 0.5;

export function entranceAllowed(gate: EntranceGate): boolean {
  return gate.enabled && gate.connected && gate.sameChannel && !gate.deafened && !gate.ignored;
}

export function entranceGain(volume: unknown, soundboardVolume: number): number {
  const base =
    typeof volume === "number" && Number.isFinite(volume) ? Math.min(Math.max(volume, 0), 1) : DEFAULT_ENTRANCE_VOLUME;
  const board = Number.isFinite(soundboardVolume) ? Math.min(Math.max(soundboardVolume, 0), 100) : 100;
  return (base * board) / 100;
}

export function entranceCue(payload: Record<string, unknown>): EntranceCue | null {
  const pick = (value: unknown): string | null => (typeof value === "string" && value !== "" ? value : null);
  const builtin = pick(payload.builtin);
  const soundId = pick(payload.sound_id);
  const guildId = pick(payload.guild_id);
  if (builtin !== null && soundId === null) {
    return { builtin, soundId: null, guildId };
  }
  if (builtin === null && soundId !== null && guildId !== null) {
    return { builtin: null, soundId, guildId };
  }
  return null;
}
