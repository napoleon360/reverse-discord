import { get } from "svelte/store";
import { idSegment, request } from "./api";
import type { Id } from "./api";
import { HIDE_MUTED_KEY } from "./channelFilter";
import { readHideMuted, withHideMuted } from "./hideMuted";
import { crosspostLabel, pendingHiddenMuted } from "./channelTexts";
import type { FollowOption, ScreeningDraft } from "./channelTexts";
import { onDispatch } from "./panels";
import { pushToast } from "./toasts";
import { app, selectChannel, setScreeningPending } from "./store";
import { attempt } from "./lateActions";
import { adoptRolePreview } from "./guildActions";
import type { Attempt, RolePreviewState } from "./store";

export type Screening = {
  guild_id: Id;
  enabled: boolean;
  description: string;
  rules: string[];
  pending: boolean;
  updated_at?: number;
};

export type ChannelFollow = {
  id: Id;
  source_guild_id: Id;
  source_guild_name: string;
  source_channel_id: Id;
  source_channel_name: string;
  target_guild_id: Id;
  target_channel_id: Id;
  target_channel_name: string;
  created_by?: Id;
  created_at: number;
};

type RolePreviewWire = {
  guild_id: Id;
  role_id: Id;
  role_name: string;
  permissions: number;
  channels: { channel_id: Id; permissions: number }[];
};

const PREVIEW_EVENTS = new Set([
  "GUILD_ROLE_CREATE",
  "GUILD_ROLE_UPDATE",
  "GUILD_ROLE_DELETE",
  "CHANNEL_CREATE",
  "CHANNEL_UPDATE",
  "CHANNEL_DELETE",
  "CHANNEL_OVERWRITE_UPDATE",
  "CHANNEL_OVERWRITE_DELETE",
  "CHANNEL_PERMISSIONS_SYNC",
]);
const PREVIEW_REFRESH_MS = 250;
const VIEW = 1;

let stopListening: (() => void) | null = null;
let refreshTimer: ReturnType<typeof setTimeout> | null = null;

function patchChannel(channelId: Id, patch: Record<string, unknown>): void {
  app.update((state) => ({
    ...state,
    channels: state.channels.map((entry) => (entry.id === channelId ? { ...entry, ...patch } : entry)),
  }));
}

export function saveVoiceStatus(channelId: Id, status: string): Promise<Attempt<string>> {
  return attempt(async () => {
    const saved = await request<{ status: string }>(
      "PUT",
      `/channels/${idSegment(channelId)}/voice-status`,
      { status },
    );
    patchChannel(channelId, { voice_status: saved.status });
    return saved.status;
  });
}

export async function setHideMuted(guildId: Id, hidden: boolean): Promise<boolean> {
  const before = get(app).hiddenMutedGuilds;
  app.update((state) => ({ ...state, hiddenMutedGuilds: withHideMuted(state.hiddenMutedGuilds, guildId, hidden) }));
  const saved = await attempt(() =>
    request("PUT", `/users/@me/guilds/${idSegment(guildId)}/channel-prefs`, {
      hide_muted_channels: hidden,
    }),
  );
  if (!saved.ok) {
    app.update((state) => ({ ...state, hiddenMutedGuilds: before, error: saved.error }));
  }
  return saved.ok;
}

export async function migrateHiddenMuted(): Promise<void> {
  let stored: string | null = null;
  try {
    stored = localStorage.getItem(HIDE_MUTED_KEY);
  } catch {
    return;
  }
  if (stored === null) {
    return;
  }
  const state = get(app);
  const member = new Set(state.guilds.map((guild) => guild.id));
  const pending = pendingHiddenMuted(readHideMuted(stored), state.hiddenMutedGuilds).filter((guildId) =>
    member.has(guildId),
  );
  for (const guildId of pending) {
    if (!(await setHideMuted(guildId, true))) {
      return;
    }
  }
  try {
    localStorage.removeItem(HIDE_MUTED_KEY);
  } catch {
    return;
  }
}

export function loadScreening(guildId: Id): Promise<Attempt<Screening>> {
  return attempt(() => request<Screening>("GET", `/guilds/${idSegment(guildId)}/screening`));
}

export function saveScreening(guildId: Id, draft: ScreeningDraft): Promise<Attempt<Screening>> {
  return attempt(() =>
    request<Screening>("PUT", `/guilds/${idSegment(guildId)}/screening`, {
      enabled: draft.enabled,
      description: draft.description.trim(),
      rules: draft.rules.map((rule) => rule.trim()).filter((rule) => rule !== ""),
    }),
  );
}

export async function acceptScreening(guildId: Id): Promise<Attempt<Screening>> {
  const accepted = await attempt(() =>
    request<Screening>("POST", `/guilds/${idSegment(guildId)}/screening/accept`),
  );
  if (accepted.ok) {
    setScreeningPending(guildId, false);
  }
  return accepted;
}

function shapedPreview(wire: RolePreviewWire): RolePreviewState {
  const channels: Record<Id, number> = {};
  for (const entry of wire.channels) {
    channels[entry.channel_id] = entry.permissions;
  }
  return {
    guildId: wire.guild_id,
    roleId: wire.role_id,
    roleName: wire.role_name,
    permissions: wire.permissions,
    channels,
  };
}

function leaveHiddenChannel(preview: RolePreviewState): void {
  const state = get(app);
  const active = state.activeChannelId;
  if (active === null || ((preview.channels[active] ?? 0) & VIEW) !== 0) {
    return;
  }
  const fallback = state.channels.find(
    (entry) => entry.kind === "text" && ((preview.channels[entry.id] ?? 0) & VIEW) !== 0,
  );
  if (fallback !== undefined) {
    void selectChannel(fallback.id);
  }
}

async function fetchPreview(guildId: Id, roleId: Id): Promise<Attempt<RolePreviewState>> {
  return attempt(async () =>
    shapedPreview(
      await request<RolePreviewWire>(
        "GET",
        `/guilds/${idSegment(guildId)}/roles/${idSegment(roleId)}/preview`,
      ),
    ),
  );
}

function scheduleRefresh(): void {
  if (refreshTimer !== null) {
    return;
  }
  refreshTimer = setTimeout(() => {
    refreshTimer = null;
    const current = get(app).rolePreview;
    if (current !== null) {
      void startRolePreview(current.guildId, current.roleId);
    }
  }, PREVIEW_REFRESH_MS);
}

export async function startRolePreview(guildId: Id, roleId: Id): Promise<Attempt<RolePreviewState>> {
  const fetched = await fetchPreview(guildId, roleId);
  if (!fetched.ok) {
    return fetched;
  }
  adoptRolePreview(fetched.value);
  leaveHiddenChannel(fetched.value);
  stopListening ??= onDispatch((event, payload) => {
    const preview = get(app).rolePreview;
    if (preview !== null && PREVIEW_EVENTS.has(event) && payload.guild_id === preview.guildId) {
      scheduleRefresh();
    }
  });
  return fetched;
}

export function stopRolePreview(): void {
  stopListening?.();
  stopListening = null;
  if (refreshTimer !== null) {
    clearTimeout(refreshTimer);
    refreshTimer = null;
  }
  adoptRolePreview(null);
}

export function followTargets(channelId: Id): Promise<Attempt<FollowOption[]>> {
  return attempt(() =>
    request<FollowOption[]>("GET", `/channels/${idSegment(channelId)}/follow-targets`),
  );
}

export function followChannel(channelId: Id, targetChannelId: Id): Promise<Attempt<ChannelFollow>> {
  return attempt(() =>
    request<ChannelFollow>("POST", `/channels/${idSegment(channelId)}/followers`, {
      target_channel_id: idSegment(targetChannelId),
    }),
  );
}

export function guildFollows(guildId: Id): Promise<Attempt<ChannelFollow[]>> {
  return attempt(() => request<ChannelFollow[]>("GET", `/guilds/${idSegment(guildId)}/follows`));
}

export function unfollow(followId: Id): Promise<Attempt<unknown>> {
  return attempt(() => request("DELETE", `/channel-follows/${idSegment(followId)}`));
}

export async function crosspost(
  channelId: Id,
  messageId: Id,
): Promise<Attempt<{ message_id: Id; delivered: number }>> {
  const published = await attempt(() =>
    request<{ message_id: Id; delivered: number }>(
      "POST",
      `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}/crosspost`,
    ),
  );
  if (published.ok) {
    app.update((state) => ({
      ...state,
      messages: state.messages.map((entry) =>
        entry.id === messageId ? { ...entry, crossposted: true } : entry,
      ),
    }));
  }
  return published;
}

export async function publishMessage(channelId: Id, messageId: Id): Promise<void> {
  const published = await crosspost(channelId, messageId);
  const { pushToast } = await import("./toasts");
  pushToast({
    title: published.ok ? "Annonce publiée" : "Publication refusée",
    body: published.ok ? crosspostLabel(published.value.delivered) : published.error,
    tone: "info",
    action: null,
  });
}

export async function configureOfficial(guildId: Id, channelId: Id, name: string): Promise<void> {
  const kit = await import("./slashCommands");
  const outcome = await kit.runSlash(guildId, channelId, "/config voir");
  if (outcome.kind === "none") {
    pushToast({ title: `${name} n'est pas encore prêt ici`, body: `${name} ne propose pas encore ses commandes sur ce serveur : réessayez dans un instant.`, tone: "info", action: null });
  } else if (outcome.kind === "error" || outcome.kind === "unloaded") {
    pushToast({ title: `${name} n'a pas pu répondre`, body: outcome.message, tone: "info", action: null });
  }
}
