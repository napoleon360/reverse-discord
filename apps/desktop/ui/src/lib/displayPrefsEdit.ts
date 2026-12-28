import { DISPLAY_KEY, FONT_PX_BASE, adoptDisplay, displayNow, normalizeDisplay } from "./displayPrefs";
import type { AccessibilityPrefs, DisplayPatch, DisplayPrefs, IdentifierTarget } from "./displayPrefs";
import { writeOwn } from "./look";

export function patchDisplay(prefs: DisplayPrefs, patch: DisplayPatch): DisplayPrefs {
  return normalizeDisplay({
    accessibility: { ...prefs.accessibility, ...(patch.accessibility ?? {}) },
    chat: { ...prefs.chat, ...(patch.chat ?? {}) },
    locale: patch.locale ?? prefs.locale,
    developer: patch.developer ?? prefs.developer,
  });
}

export function developerIdentifier(enabled: boolean, target: IdentifierTarget): string | null {
  if (!enabled) {
    return null;
  }
  switch (target.kind) {
    case "member":
      return target.userId;
    case "channel":
      return target.channelId;
    case "guild":
      return target.guildId;
    case "message":
      return target.messageId;
  }
}

export function effectiveFontPx(prefs: AccessibilityPrefs, serverScale: number): number {
  return prefs.fontPx ?? Math.round((FONT_PX_BASE * serverScale) / 100);
}

export function setDisplay(patch: DisplayPatch): DisplayPrefs {
  const next = patchDisplay(displayNow(), patch);
  writeOwn(DISPLAY_KEY, JSON.stringify(next));
  adoptDisplay(next);
  return next;
}
