export type NowActivity = {
  kind: string;
  name: string;
  details?: string | null;
  state?: string | null;
  started_at?: number | null;
};

export type NowVoice = { guildId: string | null; channelId: string; since: number | null };

export type NowEntry = {
  userId: string;
  activities: NowActivity[];
  voice: { guildId: string; channelId: string; since: number | null } | null;
  since: number;
};

export type NowInput = {
  friendIds: readonly string[];
  rich: Readonly<Record<string, { activities: readonly NowActivity[] } | undefined>>;
  voiceStates: Readonly<Record<string, NowVoice | undefined>>;
  presences: Readonly<Record<string, string | undefined>>;
};

const SHOWN = new Set(["playing", "listening", "watching", "streaming"]);

export function activeNow(input: NowInput): NowEntry[] {
  const entries: NowEntry[] = [];
  for (const userId of input.friendIds) {
    const offline = (input.presences[userId] ?? "offline") === "offline";
    const activities = offline ? [] : (input.rich[userId]?.activities ?? []).filter((activity) => SHOWN.has(activity.kind));
    const state = input.voiceStates[userId];
    const voice =
      state !== undefined && state.guildId !== null
        ? { guildId: state.guildId, channelId: state.channelId, since: state.since }
        : null;
    if (activities.length === 0 && voice === null) {
      continue;
    }
    const starts = activities
      .map((activity) => activity.started_at)
      .filter((at): at is number => typeof at === "number");
    if (voice?.since !== null && voice?.since !== undefined) {
      starts.push(voice.since);
    }
    entries.push({ userId, activities: [...activities], voice, since: starts.length > 0 ? Math.min(...starts) : 0 });
  }
  return entries.sort(
    (left, right) =>
      Number(right.voice !== null) - Number(left.voice !== null) ||
      left.since - right.since ||
      left.userId.localeCompare(right.userId),
  );
}

export function voiceGroups(entries: readonly NowEntry[]): Map<string, string[]> {
  const groups = new Map<string, string[]>();
  for (const entry of entries) {
    if (entry.voice !== null) {
      const key = entry.voice.channelId;
      groups.set(key, [...(groups.get(key) ?? []), entry.userId]);
    }
  }
  return groups;
}

export function activityLine(activity: NowActivity): string {
  const verb =
    activity.kind === "listening"
      ? "Écoute"
      : activity.kind === "watching"
        ? "Regarde"
        : activity.kind === "streaming"
          ? "Diffuse"
          : "Joue à";
  return `${verb} ${activity.name}`;
}
