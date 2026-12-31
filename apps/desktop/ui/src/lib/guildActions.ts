import { get } from "svelte/store";
import * as api from "./apiAll";
import type { AdminGuild, AdminOverview, AdminUser, Channel, ChannelKind, ChannelOverwrite, ChannelPatch, CustomEmoji, Guild, GuildMemberProfile, GuildPatch, GuildProfilePatch, Id, InstanceInvite, InstancePrivacy, InstanceSettings, InstanceSettingsPatch, InviteInfo, OverwriteTarget, Report, ReportStatus, Role, RoleSpec } from "./apiAll";
import { formatBytes } from "./format";
import { MODERATION_PERMISSIONS, grantsAny } from "./permissions";
import { BASE_URL_KEY, app, applyMemberProfile, arrangeChannels, count, describe, dropOverwrite, dropSession, forgetGuild, forgetRole, guildPermissions, isEveryoneRole, loadChannelPermissions, loadInstance, openChannel, openGuild, refreshChannelPermissions, remember, replaceGuild, run, setSoundboard, sortChannels, sortRoles, upsertChannel, upsertOverwrite } from "./store";
import { AVATAR_MAX_BYTES, attempt } from "./lateActions";
import { attemptImage } from "./deferredActions";
import { releaseSession } from "./vaultGate";
import type { AppState, Attempt, InviteOptions, RolePreviewState } from "./store";

export function adoptRolePreview(preview: RolePreviewState | null): void {
  app.update((state) => ({
    ...state,
    rolePreview: preview,
    channelPermissions:
      preview !== null && state.activeChannelId !== null
        ? (preview.channels[state.activeChannelId] ?? 0)
        : state.channelPermissions,
  }));
  const channelId = get(app).activeChannelId;
  if (preview === null && channelId !== null) {
    void loadChannelPermissions(channelId).catch(() => undefined);
  }
}

export async function switchServer(serverUrl: string): Promise<string | null> {
  let target: string;
  try {
    target = api.normalizeBaseUrl(serverUrl);
    await api.fetchInstance(target);
  } catch (failure) {
    return describe(failure);
  }
  if (target === api.getBaseUrl()) {
    return null;
  }
  const signedIn = get(app).user !== null;
  if (signedIn) {
    const leaving = get(app).user?.id ?? null;
    await api.logout();
    releaseSession(api.getBaseUrl(), leaving);
  }
  api.configure({ baseUrl: target });
  remember(BASE_URL_KEY, api.getBaseUrl());
  app.update((state) => ({ ...state, baseUrl: api.getBaseUrl(), instance: null }));
  if (signedIn) {
    dropSession(null, true);
  }
  await loadInstance(api.getBaseUrl());
  return null;
}

export function adoptGuild(guild: Guild): void {
  app.update((state) => {
    if (state.guilds.some((existing) => existing.id === guild.id)) {
      return state;
    }
    return { ...state, guilds: [...state.guilds, guild] };
  });
}

export async function addGuild(
  name: string,
  template: api.GuildTemplate | null = null,
  icon: File | null = null,
): Promise<Attempt<Guild>> {
  return attempt(async () => {
    let guild = await api.createGuild(name, template);
    if (icon !== null) {
      guild = await api.uploadGuildArtwork(guild.id, "icon", icon).catch(() => guild);
    }
    adoptGuild(guild);
    await openGuild(guild.id);
    return guild;
  });
}

export async function addChannel(
  name: string,
  kind: ChannelKind,
  parentId: Id | null = null,
): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    const channel = await api.createChannel(guildId, name, kind, parentId);
    upsertChannel(channel);
    if (channel.kind === "text") {
      await openChannel(channel.id);
    }
    return true;
  });
  return outcome === true;
}

export async function editChannel(channelId: Id, patch: ChannelPatch): Promise<boolean> {
  const outcome = await run(async () => {
    upsertChannel(await api.updateChannel(channelId, patch));
    return true;
  });
  return outcome === true;
}

export function channelSiblings(channels: Channel[], channel: Channel): Channel[] {
  const grouped =
    channel.kind === "category"
      ? channels.filter((entry) => entry.kind === "category")
      : channels.filter(
          (entry) => entry.kind !== "category" && entry.parent_id === channel.parent_id,
        );
  return sortChannels(grouped);
}

export async function moveChannel(channelId: Id, direction: -1 | 1): Promise<boolean> {
  const { activeGuildId: guildId, channels } = get(app);
  const channel = channels.find((entry) => entry.id === channelId);
  if (guildId === null || channel === undefined) {
    return false;
  }
  const siblings = channelSiblings(channels, channel);
  const from = siblings.findIndex((entry) => entry.id === channelId);
  const to = from + direction;
  if (from < 0 || to < 0 || to >= siblings.length) {
    return false;
  }
  const reordered = [...siblings];
  reordered[from] = siblings[to];
  reordered[to] = siblings[from];
  const placements = reordered
    .map((entry, position) => ({ id: entry.id, position, previous: entry.position }))
    .filter((entry) => entry.position !== entry.previous)
    .map(({ id, position }) => ({ id, position }));
  return arrangeChannels(placements);
}

export async function makeInvite(options: InviteOptions = {}): Promise<string | null> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return null;
  }
  const invite = await run(() => api.createInvite(guildId, options));
  return invite?.code ?? null;
}

export async function fetchInvites(): Promise<InviteInfo[] | null> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return null;
  }
  const listed = await run(() => api.listInvites(guildId));
  return listed ?? null;
}

export async function revokeGuildInvite(code: string): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.revokeInvite(guildId, code);
    return true;
  });
  return outcome === true;
}

export async function saveGuild(patch: GuildPatch): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    replaceGuild(await api.updateGuild(guildId, patch));
    return true;
  });
  return outcome === true;
}

export async function transferOwnership(userId: Id): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    replaceGuild(await api.transferGuild(guildId, userId));
    return true;
  });
  return outcome === true;
}

export async function removeGuild(): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteGuild(guildId);
    forgetGuild(guildId);
    return true;
  });
  return outcome === true;
}

export async function saveOverwrite(
  channelId: Id,
  targetId: Id,
  targetKind: OverwriteTarget,
  allow: number,
  deny: number,
): Promise<boolean> {
  const outcome = await run(async () => {
    const saved = await api.putOverwrite(channelId, targetId, targetKind, allow, deny);
    const overwrite: ChannelOverwrite = {
      channel_id: channelId,
      target_id: targetId,
      target_kind: targetKind,
      allow: count(saved?.allow ?? allow),
      deny: count(saved?.deny ?? deny),
    };
    app.update((state) => upsertOverwrite(state, overwrite));
    return true;
  });
  if (outcome === true && get(app).activeChannelId === channelId) {
    refreshChannelPermissions();
  }
  return outcome === true;
}

export async function resetOverwrite(channelId: Id, targetId: Id): Promise<boolean> {
  const outcome = await run(async () => {
    await api.deleteOverwrite(channelId, targetId);
    app.update((state) => dropOverwrite(state, channelId, targetId));
    return true;
  });
  if (outcome === true && get(app).activeChannelId === channelId) {
    refreshChannelPermissions();
  }
  return outcome === true;
}

export async function saveRole(roleId: Id | null, spec: RoleSpec): Promise<Role | null> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return null;
  }
  const saved = await run(() =>
    roleId === null ? api.createRole(guildId, spec) : api.updateRole(guildId, roleId, spec),
  );
  if (saved === undefined) {
    return null;
  }
  app.update((state) => {
    if (state.activeGuildId !== guildId) {
      return state;
    }
    const others = state.roles.filter((role) => role.id !== saved.id);
    return { ...state, roles: sortRoles([...others, saved]) };
  });
  if (isEveryoneRole(saved)) {
    refreshChannelPermissions();
  }
  return saved;
}

export async function removeRole(roleId: Id): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteRole(guildId, roleId);
    app.update((state) => forgetRole(state, roleId));
    return true;
  });
  return outcome === true;
}

export async function addSound(
  guildId: Id,
  file: File,
  name: string,
  emoji: string,
  volume: number,
): Promise<boolean> {
  const created = await run(() => api.uploadSound(guildId, file, name, emoji, volume));
  if (created === undefined) {
    return false;
  }
  setSoundboard((soundboard) => ({
    ...soundboard,
    sounds: {
      ...soundboard.sounds,
      [guildId]: [...(soundboard.sounds[guildId] ?? []).filter((sound) => sound.id !== created.id), created],
    },
  }));
  return true;
}

export async function removeSound(guildId: Id, soundId: Id): Promise<boolean> {
  const removed = await run(async () => {
    await api.deleteSound(guildId, soundId);
    return true;
  });
  if (removed !== true) {
    return false;
  }
  (await import("./soundboard")).forgetSound(`sound:${soundId}`);
  setSoundboard((soundboard) => ({
    ...soundboard,
    sounds: {
      ...soundboard.sounds,
      [guildId]: (soundboard.sounds[guildId] ?? []).filter((sound) => sound.id !== soundId),
    },
  }));
  return true;
}

export function canModerateGuild(state: AppState): boolean {
  return grantsAny(guildPermissions(state), MODERATION_PERMISSIONS);
}

export function closeGuildModeration(): void {
  app.update((state) => ({ ...state, bans: null, audit: null, reports: null }));
}

export async function changeGuildArtwork(
  guildId: Id,
  kind: api.GuildArtwork,
  file: File | null,
): Promise<Attempt<Guild>> {
  const ceiling = kind === "icon" ? AVATAR_MAX_BYTES : api.BANNER_MAX_BYTES;
  if (file !== null && file.size > ceiling) {
    return { ok: false, error: `Image trop volumineuse (${formatBytes(ceiling)} au maximum)` };
  }
  const outcome = await attemptImage(
    kind === "icon" ? "icon" : "guild-banner",
    ceiling,
    () =>
      file === null
        ? api.removeGuildArtwork(guildId, kind)
        : api.uploadGuildArtwork(guildId, kind, file),
    {
      403: "Il faut la permission « Gérer le serveur »",
      429: "Trop de changements d'image, réessayez plus tard",
    },
  );
  if (outcome.ok) {
    replaceGuild(outcome.value);
  }
  return outcome;
}

export async function addGuildEmoji(
  guildId: Id,
  name: string,
  file: File,
): Promise<Attempt<CustomEmoji>> {
  if (file.size > api.EMOJI_MAX_BYTES) {
    return { ok: false, error: "Image trop volumineuse (2 Mio au maximum)" };
  }
  const outcome = await attempt(() => api.uploadGuildEmoji(guildId, name, file), {
    400: "Emoji refusé : nom de 2 à 32 lettres, chiffres ou « _ », image PNG, WebP ou GIF, nom libre sur ce serveur",
    403: "Il faut la permission « Gérer le serveur »",
    413: "Image trop volumineuse (2 Mio au maximum)",
    429: "Trop de changements d'emojis, réessayez plus tard",
  });
  if (outcome.ok) {
    const added = outcome.value;
    app.update((state) => {
      const current = (state.emojis[guildId] ?? []).filter((emoji) => emoji.id !== added.id);
      return { ...state, emojis: { ...state.emojis, [guildId]: [...current, added] } };
    });
  }
  return outcome;
}

export async function removeGuildEmoji(guildId: Id, emojiId: Id): Promise<Attempt<void>> {
  const outcome = await attempt(() => api.deleteGuildEmoji(guildId, emojiId), {
    403: "Seul l'auteur de l'emoji ou un gestionnaire du serveur peut le supprimer",
    404: "Emoji introuvable",
    429: "Trop de changements d'emojis, réessayez plus tard",
  });
  if (outcome.ok) {
    app.update((state) => ({
      ...state,
      emojis: {
        ...state.emojis,
        [guildId]: (state.emojis[guildId] ?? []).filter((emoji) => emoji.id !== emojiId),
      },
    }));
  }
  return outcome;
}

export function fetchGuildProfile(guildId: Id): Promise<Attempt<GuildMemberProfile>> {
  return attempt(() => api.myGuildProfile(guildId), { 404: "Vous n'êtes pas membre de ce serveur" });
}

export async function saveGuildProfile(
  guildId: Id,
  patch: GuildProfilePatch,
): Promise<Attempt<GuildMemberProfile>> {
  const outcome = await attempt(() => api.updateGuildProfile(guildId, patch), {
    400: "Profil refusé : surnom de 32 caractères et biographie de 190 caractères au plus",
    404: "Vous n'êtes pas membre de ce serveur",
    429: "Trop de modifications, réessayez dans un instant",
  });
  if (outcome.ok) {
    applyMemberProfile(outcome.value);
  }
  return outcome;
}

export async function changeGuildAvatar(
  guildId: Id,
  file: File | null,
  fields: Record<string, string> = {},
): Promise<Attempt<GuildMemberProfile>> {
  if (file !== null && file.size > AVATAR_MAX_BYTES) {
    return { ok: false, error: "Image trop volumineuse (8 Mio au maximum)" };
  }
  const outcome = await attempt(
    () => (file === null ? api.removeGuildAvatar(guildId) : api.uploadGuildAvatar(guildId, file, fields)),
    {
      400: "Image refusée : envoyez une image PNG, JPEG, GIF ou WebP valide",
      413: "Image trop volumineuse (8 Mio au maximum)",
      429: "Trop de changements d'image, réessayez plus tard",
    },
  );
  if (outcome.ok) {
    applyMemberProfile(outcome.value);
  }
  return outcome;
}

export function fetchAdminOverview(): Promise<Attempt<AdminOverview>> {
  return attempt(() => api.adminOverview());
}

export function fetchAdminSettings(): Promise<Attempt<InstanceSettings>> {
  return attempt(() => api.adminSettings());
}

export async function saveAdminSettings(
  patch: InstanceSettingsPatch,
): Promise<Attempt<InstanceSettings>> {
  const outcome = await attempt(() => api.updateAdminSettings(patch));
  if (outcome.ok) {
    const saved = outcome.value;
    app.update((state) => ({
      ...state,
      instance: { registration_mode: saved.registration_mode, max_file_bytes: saved.max_file_bytes },
      account:
        state.account === null ? null : { ...state.account, max_file_bytes: saved.max_file_bytes },
    }));
  }
  return outcome;
}

export function saveAdminPrivacy(policy: string): Promise<Attempt<InstancePrivacy>> {
  return attempt(() => api.updatePrivacyPolicy(policy), {
    400: `Texte refusé : ${api.PRIVACY_POLICY_MAX.toLocaleString("fr-FR")} caractères au maximum`,
  });
}

export function fetchAdminInvites(): Promise<Attempt<InstanceInvite[]>> {
  return attempt(() => api.listAdminInvites());
}

export function fetchAdminUsers(query: string, offset: number, limit: number): Promise<Attempt<AdminUser[]>> {
  return attempt(() => api.listAdminUsers({ query, offset, limit }));
}

export function fetchAdminGuilds(): Promise<Attempt<AdminGuild[]>> {
  return attempt(() => api.listAdminGuilds());
}

export function fetchAdminReports(status: ReportStatus | null): Promise<Attempt<Report[]>> {
  return attempt(() => api.listAdminReports(status));
}
