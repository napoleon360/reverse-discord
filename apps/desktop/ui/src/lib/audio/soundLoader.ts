import type { SoundId } from "./soundManifest";

type Engine = typeof import("./soundEngine");

const PACKS_WAIT_MS = 1500;

let engine: Engine | null = null;
let loading: Promise<Engine | null> | null = null;
let calm = false;
let unlockWanted = false;
const pendingLoops = new Map<SoundId, () => number>();

function loadEngine(): Promise<Engine | null> {
  loading ??= Promise.all([
    import("./soundEngine"),
    import("../mods/packLink").then(
      (link) => Promise.race([link.linkPacks(), new Promise<void>((resolve) => setTimeout(resolve, PACKS_WAIT_MS))]),
      () => undefined,
    ),
  ]).then(
    ([loaded]) => {
      engine = loaded;
      loaded.setCalmSounds(calm);
      if (unlockWanted) {
        loaded.installAudioUnlock();
      }
      for (const [id, gain] of pendingLoops) {
        loaded.startLoop(id, gain);
      }
      pendingLoops.clear();
      return loaded;
    },
    () => {
      loading = null;
      return null;
    },
  );
  return loading;
}

export function installAudioUnlock(): void {
  unlockWanted = true;
  if (engine === null) {
    void loadEngine();
  } else {
    engine.installAudioUnlock();
  }
}

export function playSound(id: SoundId, level: number): boolean {
  if (engine !== null) {
    return engine.playSound(id, level);
  }
  void loadEngine().then((loaded) => loaded?.playSound(id, level));
  return false;
}

export async function previewSound(id: SoundId, level: number): Promise<boolean> {
  const loaded = await loadEngine();
  return loaded === null ? false : loaded.previewSound(id, level);
}

export function setCalmSounds(next: boolean): void {
  calm = next;
  engine?.setCalmSounds(next);
}

export function startLoop(id: SoundId, gain: () => number): void {
  if (engine !== null) {
    engine.startLoop(id, gain);
    return;
  }
  pendingLoops.set(id, gain);
  void loadEngine();
}

export function stopLoop(id: SoundId): void {
  pendingLoops.delete(id);
  engine?.stopLoop(id);
}
