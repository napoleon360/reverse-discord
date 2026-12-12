import { soundAudio } from "./apiExtra";
import type { EntranceCue } from "./entranceGate";
import { SOUND_MAX_SECONDS, builtinBuffer, soundBuffer } from "./soundboard";

type Routed = AudioContext & { setSinkId?: (sinkId: string) => Promise<void> };

let context: Routed | null = null;
let routed: string | null = null;

async function bufferFor(cue: EntranceCue): Promise<AudioBuffer | null> {
  if (cue.builtin !== null) {
    return builtinBuffer(cue.builtin);
  }
  const { soundId, guildId } = cue;
  if (soundId === null || guildId === null) {
    return null;
  }
  return soundBuffer(`sound:${soundId}`, () => soundAudio(guildId, soundId));
}

export async function playEntrance(cue: EntranceCue, gain: number, sinkId: string | null): Promise<boolean> {
  if (gain <= 0 || typeof AudioContext !== "function") {
    return false;
  }
  const buffer = await bufferFor(cue);
  if (buffer === null) {
    return false;
  }
  context ??= new AudioContext() as Routed;
  const output = context;
  if (sinkId !== routed && typeof output.setSinkId === "function") {
    routed = sinkId;
    await output.setSinkId(sinkId ?? "").catch(() => undefined);
  }
  if (output.state === "suspended") {
    await output.resume().catch(() => undefined);
  }
  const source = output.createBufferSource();
  source.buffer = buffer;
  const level = output.createGain();
  level.gain.value = gain;
  source.connect(level).connect(output.destination);
  source.start();
  source.stop(output.currentTime + Math.min(buffer.duration, SOUND_MAX_SECONDS));
  return true;
}
