export const VOICE_STATUS_MAX = 64;
export const SCREENING_RULES_MAX = 16;
export const SCREENING_RULE_MAX = 300;
export const SCREENING_DESCRIPTION_MAX = 300;

export type TopicSegment = { text: string; href: string | null };

const LINK = /https?:\/\/[^\s<>"']+/g;
const TRAILING = /[).,;:!?»]+$/;

export function topicSegments(topic: string): TopicSegment[] {
  const segments: TopicSegment[] = [];
  let cursor = 0;
  for (const match of topic.matchAll(LINK)) {
    const start = match.index ?? 0;
    const raw = match[0];
    const trimmed = raw.replace(TRAILING, "");
    if (start > cursor) {
      segments.push({ text: topic.slice(cursor, start), href: null });
    }
    let safe: string | null = null;
    try {
      const parsed = new URL(trimmed);
      safe = parsed.protocol === "https:" || parsed.protocol === "http:" ? parsed.href : null;
    } catch {
      safe = null;
    }
    segments.push({ text: trimmed, href: safe });
    cursor = start + trimmed.length;
  }
  if (cursor < topic.length) {
    segments.push({ text: topic.slice(cursor), href: null });
  }
  return segments.reduce<TopicSegment[]>((merged, segment) => {
    const last = merged[merged.length - 1];
    if (last !== undefined && last.href === null && segment.href === null) {
      merged[merged.length - 1] = { text: last.text + segment.text, href: null };
    } else {
      merged.push(segment);
    }
    return merged;
  }, []);
}

export const VOICE_STATUS_SUGGESTIONS: readonly string[] = ["🎮 En game", "😌 Chill", "📚 Études", "🎵 Musique"];

const STATUS_HIDDEN = /[\p{Cc}\u061C\u200E\u200F\u202A-\u202E\u2066-\u2069]/u;
const STATUS_BLANK =
  /^[\s\u00AD\u034F\u061C\u115F\u1160\u17B4\u17B5\u180B-\u180F\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u206F\u3164\uFE00-\uFE0F\uFEFF\uFFA0\u{1D173}-\u{1D17A}\u{E0000}-\u{E007F}\u{E0100}-\u{E01EF}]+$/u;

export function voiceStatusIssue(raw: string): string | null {
  const value = raw.trim();
  if (/[\r\n\u2028\u2029]/.test(value)) {
    return "Le statut tient sur une seule ligne";
  }
  if (STATUS_HIDDEN.test(value)) {
    return "Le statut ne peut pas contenir de caractère de contrôle ni de marque de sens d'écriture";
  }
  if (STATUS_BLANK.test(value)) {
    return "Le statut doit contenir au moins un caractère visible";
  }
  return [...value].length > VOICE_STATUS_MAX ? `${VOICE_STATUS_MAX} caractères au plus` : null;
}

export type ScreeningDraft = { enabled: boolean; description: string; rules: string[] };

export function cleanRules(rules: readonly string[]): string[] {
  return rules.map((rule) => rule.trim()).filter((rule) => rule !== "");
}

export function screeningIssue(draft: ScreeningDraft): string | null {
  const rules = cleanRules(draft.rules);
  if (rules.length > SCREENING_RULES_MAX) {
    return `${SCREENING_RULES_MAX} règles au plus`;
  }
  if (rules.some((rule) => [...rule].length > SCREENING_RULE_MAX)) {
    return `Chaque règle tient en ${SCREENING_RULE_MAX} caractères`;
  }
  if ([...draft.description.trim()].length > SCREENING_DESCRIPTION_MAX) {
    return `La description tient en ${SCREENING_DESCRIPTION_MAX} caractères`;
  }
  if (draft.enabled && rules.length === 0) {
    return "Ajoutez au moins une règle avant d'activer l'écran de règlement";
  }
  return null;
}

export function movedRule(rules: readonly string[], index: number, step: -1 | 1): string[] {
  const target = index + step;
  if (index < 0 || index >= rules.length || target < 0 || target >= rules.length) {
    return [...rules];
  }
  const next = [...rules];
  [next[index], next[target]] = [next[target], next[index]];
  return next;
}

export type FollowOption = {
  guild_id: string;
  guild_name: string;
  channel_id: string;
  channel_name: string;
  followed?: boolean;
};

export type FollowGroup = { guildId: string; guildName: string; options: FollowOption[] };

export function followGroups(options: readonly FollowOption[]): FollowGroup[] {
  const groups: FollowGroup[] = [];
  for (const option of options) {
    let group = groups.find((entry) => entry.guildId === option.guild_id);
    if (group === undefined) {
      group = { guildId: option.guild_id, guildName: option.guild_name, options: [] };
      groups.push(group);
    }
    group.options.push(option);
  }
  return groups;
}

export function pendingHiddenMuted(local: readonly string[], server: readonly string[]): string[] {
  return local.filter((guildId) => !server.includes(guildId));
}

export function crosspostLabel(delivered: number): string {
  if (delivered === 0) {
    return "Publié : aucun serveur ne suit encore ce salon";
  }
  return delivered === 1 ? "Publié vers 1 serveur" : `Publié vers ${delivered} serveurs`;
}
