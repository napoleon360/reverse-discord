export const PACKS_MAX = 16;
export const PACKS_BYTES_MAX = 64 * 1024 * 1024;
export const PACK_NAME_MAX = 64;

export type PackSoundMeta = {
  id: string;
  path: string;
  container: string;
  duration: number;
  size: number;
  loudnessDb: number | null;
  gainDb: number;
};

export type PackMeta = {
  id: string;
  modId: string;
  name: string;
  version: string;
  author: string;
  description: string;
  sha256: string;
  source: "import" | "creator";
  installedAt: number;
  bytes: number;
  sounds: PackSoundMeta[];
};

export type StackEntry = { id: string; enabled: boolean; normalize: boolean };

export type Winner = { soundId: string; packId: string; packName: string; gainDb: number };

export type StackOutcome = { ok: true; stack: StackEntry[] } | { ok: false; error: string };

export function orderedPacks(stack: readonly StackEntry[], packs: readonly PackMeta[]): { entry: StackEntry; pack: PackMeta }[] {
  const byId = new Map(packs.map((pack) => [pack.id, pack]));
  const out: { entry: StackEntry; pack: PackMeta }[] = [];
  for (const entry of stack) {
    const pack = byId.get(entry.id);
    if (pack !== undefined) {
      out.push({ entry, pack });
    }
  }
  return out;
}

export function resolveWinners(stack: readonly StackEntry[], packs: readonly PackMeta[], safe: boolean): Map<string, Winner> {
  const winners = new Map<string, Winner>();
  if (safe) {
    return winners;
  }
  for (const { entry, pack } of orderedPacks(stack, packs)) {
    if (!entry.enabled) {
      continue;
    }
    for (const sound of pack.sounds) {
      if (!winners.has(sound.id)) {
        winners.set(sound.id, {
          soundId: sound.id,
          packId: pack.id,
          packName: pack.name,
          gainDb: entry.normalize ? sound.gainDb : 0,
        });
      }
    }
  }
  return winners;
}

export function shadowedSounds(stack: readonly StackEntry[], packs: readonly PackMeta[], packId: string): Map<string, string> {
  const shadowed = new Map<string, string>();
  const seen = new Map<string, string>();
  for (const { entry, pack } of orderedPacks(stack, packs)) {
    if (!entry.enabled) {
      continue;
    }
    for (const sound of pack.sounds) {
      const owner = seen.get(sound.id);
      if (pack.id === packId && owner !== undefined) {
        shadowed.set(sound.id, owner);
      }
      if (owner === undefined) {
        seen.set(sound.id, pack.name);
      }
    }
  }
  return shadowed;
}

export function totalPackBytes(packs: readonly PackMeta[]): number {
  return packs.reduce((sum, pack) => sum + pack.bytes, 0);
}

export function addToStack(
  stack: readonly StackEntry[],
  packs: readonly PackMeta[],
  incoming: PackMeta,
): { ok: true; stack: StackEntry[]; replaced: PackMeta | null } | { ok: false; error: string } {
  const replaced = packs.find((pack) => pack.modId === incoming.modId) ?? null;
  const others = packs.filter((pack) => pack.id !== replaced?.id);
  if (replaced === null && packs.length >= PACKS_MAX) {
    return { ok: false, error: `${PACKS_MAX} packs de sons au plus : supprimez-en un avant d'en ajouter un autre.` };
  }
  if (totalPackBytes(others) + incoming.bytes > PACKS_BYTES_MAX) {
    return { ok: false, error: "Espace des packs de sons plein (64 Mo) : supprimez un pack avant d'en ajouter un autre." };
  }
  if (replaced !== null) {
    return {
      ok: true,
      replaced,
      stack: stack.map((entry) => (entry.id === replaced.id ? { ...entry, id: incoming.id } : entry)),
    };
  }
  return { ok: true, replaced: null, stack: [{ id: incoming.id, enabled: true, normalize: true }, ...stack] };
}

export function toggleInStack(stack: readonly StackEntry[], id: string, enabled: boolean): StackEntry[] {
  return stack.map((entry) => (entry.id === id ? { ...entry, enabled } : entry));
}

export function normalizeInStack(stack: readonly StackEntry[], id: string, normalize: boolean): StackEntry[] {
  return stack.map((entry) => (entry.id === id ? { ...entry, normalize } : entry));
}

export function moveInStack(stack: readonly StackEntry[], id: string, delta: number): StackEntry[] {
  const index = stack.findIndex((entry) => entry.id === id);
  const target = index + delta;
  if (index < 0 || target < 0 || target >= stack.length) {
    return [...stack];
  }
  const next = [...stack];
  const [moved] = next.splice(index, 1);
  next.splice(target, 0, moved);
  return next;
}

export function removeFromStack(stack: readonly StackEntry[], id: string): StackEntry[] {
  return stack.filter((entry) => entry.id !== id);
}

export function readStack(value: unknown, packs: readonly PackMeta[]): StackEntry[] {
  const known = new Set(packs.map((pack) => pack.id));
  const out: StackEntry[] = [];
  if (Array.isArray(value)) {
    for (const raw of value) {
      if (typeof raw !== "object" || raw === null) {
        continue;
      }
      const entry = raw as Record<string, unknown>;
      if (typeof entry.id === "string" && known.has(entry.id) && !out.some((item) => item.id === entry.id)) {
        out.push({ id: entry.id, enabled: entry.enabled !== false, normalize: entry.normalize !== false });
      }
    }
  }
  for (const pack of packs) {
    if (!out.some((entry) => entry.id === pack.id)) {
      out.push({ id: pack.id, enabled: false, normalize: true });
    }
  }
  return out;
}

export function packsActive(stack: readonly StackEntry[], packs: readonly PackMeta[]): boolean {
  return resolveWinners(stack, packs, false).size > 0;
}

export type SoundGroup = { key: string; title: string; match: (id: string) => boolean };

export const SOUND_GROUPS: readonly SoundGroup[] = [
  { key: "voice", title: "Vocal", match: (id) => id.startsWith("voice.") },
  { key: "stream", title: "Partage d'écran", match: (id) => id.startsWith("stream.") },
  { key: "calls", title: "Appels", match: (id) => id.startsWith("call.") },
  { key: "chat", title: "Chat", match: (id) => id.startsWith("chat.") || id.startsWith("ui.") },
  {
    key: "games",
    title: "Mini-jeux",
    match: (id) => !["voice.", "stream.", "call.", "chat.", "ui."].some((prefix) => id.startsWith(prefix)),
  },
];

export function soundIdFromFileName(name: string, ids: readonly string[]): string | null {
  const base = name.toLowerCase().replace(/\.[a-z0-9]+$/, "");
  return ids.find((id) => id === base) ?? null;
}

export function packVersionBump(version: string): string {
  const match = /^(\d{1,4})\.(\d{1,4})\.(\d{1,4})$/.exec(version);
  if (match === null) {
    return "1.0.0";
  }
  const patch = Math.min(9999, Number(match[3]) + 1);
  return `${match[1]}.${match[2]}.${patch}`;
}
