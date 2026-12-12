import { superReactionQuota } from "./apiExtra";
import type { SuperReactionQuota } from "./apiExtra";
import type { Id } from "./api";
import { displayNow } from "./displayPrefs";
import { localeTag } from "./format";
import { app } from "./store";
import { limitText, quotaLine } from "./superQuotaText";

export function resetClock(quota: SuperReactionQuota): string | null {
  if (quota.reset_at === null) {
    return null;
  }
  const prefs = displayNow();
  return new Date(quota.reset_at * 1000).toLocaleTimeString(localeTag(prefs.locale), {
    hour: "2-digit",
    minute: "2-digit",
    hour12: prefs.chat.clock === "12h",
  });
}

export function quotaSummary(quota: SuperReactionQuota): string {
  return quotaLine(quota, resetClock(quota));
}

export async function loadQuota(guildId: Id | null): Promise<SuperReactionQuota | null> {
  try {
    return await superReactionQuota(guildId);
  } catch {
    return null;
  }
}

export async function explainSuperLimit(guildId: Id | null): Promise<void> {
  const quota = await loadQuota(guildId);
  app.update((state) => ({ ...state, error: limitText(quota, quota === null ? null : resetClock(quota)) }));
}
