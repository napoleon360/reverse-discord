import type { SoundId } from "./soundManifest";
import { SOUND_CATEGORIES, normalizeSoundPrefs } from "./soundPrefs";
import type { SoundPrefs, SoundPrefsPatch } from "./soundPrefs";

export function patchSoundPrefs(prefs: SoundPrefs, patch: SoundPrefsPatch): SoundPrefs {
  const off = new Set<SoundId>(prefs.off);
  for (const [id, enabled] of Object.entries(patch.sounds ?? {}) as [SoundId, boolean | undefined][]) {
    if (enabled === true) {
      off.delete(id);
    } else if (enabled === false) {
      off.add(id);
    }
  }
  const categories = { ...prefs.categories };
  for (const category of SOUND_CATEGORIES) {
    const change = patch.categories?.[category];
    if (change !== undefined) {
      categories[category] = { ...categories[category], ...change };
    }
  }
  return normalizeSoundPrefs({
    ...prefs,
    master: patch.master ?? prefs.master,
    categories,
    off: Array.from(off),
    duckWhileSpeaking: patch.duckWhileSpeaking ?? prefs.duckWhileSpeaking,
    nightSoftening: patch.nightSoftening ?? prefs.nightSoftening,
  });
}
