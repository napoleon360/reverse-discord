import type { SuperReactionQuota } from "./apiExtra";

function plural(count: number, word: string): string {
  return `${count} ${word}${count > 1 ? "s" : ""}`;
}

function scopeText(quota: SuperReactionQuota): string {
  return quota.scope === "guild" ? "sur ce serveur" : "sur cette instance";
}

export function superDisabled(quota: SuperReactionQuota): boolean {
  return quota.limit === 0;
}

export function quotaLine(quota: SuperReactionQuota, clock: string | null): string {
  if (superDisabled(quota)) {
    return quota.scope === "guild" ? "Désactivées sur ce serveur" : "Désactivées sur cette instance";
  }
  if (quota.remaining > 0) {
    return `${plural(quota.remaining, "restante")} sur ${quota.limit} cette heure`;
  }
  return clock === null ? "Limite atteinte pour cette heure" : `Limite atteinte, prochaine vers ${clock}`;
}

export function limitText(quota: SuperReactionQuota | null, clock: string | null): string {
  if (quota === null) {
    return "Vous avez atteint la limite horaire de Super Réactions : réessayez un peu plus tard.";
  }
  if (superDisabled(quota)) {
    return quota.scope === "guild"
      ? "Les Super Réactions sont désactivées sur ce serveur."
      : "Les Super Réactions sont désactivées sur cette instance.";
  }
  const head = `Vous avez atteint la limite de ${plural(quota.limit, "Super Réaction")} par heure ${scopeText(quota)}.`;
  return clock === null ? head : `${head} Prochaine possible vers ${clock}.`;
}
