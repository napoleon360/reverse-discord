import { get } from "svelte/store";
import { NO_RICH } from "./richPresence";
import type { RichPresence } from "./richPresence";
import * as api from "./apiAll";
import type { DmMessage, Id, Poll, NotificationLevel, NotificationScope, ProfilePatch, Role, User } from "./apiAll";
import { findSetting } from "./preferences";
import { ADMINISTRATOR, ALL_PERMISSIONS, BAN_MEMBERS, DEAFEN_MEMBERS, KICK_MEMBERS, MANAGE_GUILD, MANAGE_NICKNAMES, MODERATE_MEMBERS, MOVE_MEMBERS, MUTE_MEMBERS, grants } from "./permissions";
import type { ShareProfile } from "./webrtc";
import { assembleShareProfile, pickerDefaults } from "./shareProfile";
import { toggledTarget } from "./whisper";
import { SOUND_PREFS_KEY } from "./audio/soundPrefs";
import { patchSoundPrefs } from "./audio/soundPrefsEdit";
import type { SoundPrefsPatch } from "./audio/soundPrefs";
import { CODE_FAILURES, LOCAL_SETS_KEY, LOCAL_SET_MAX, VOLUMES_KEY, adoptIgnores, app, callOthers, clampPercent, describe, dropChannel, dropDmMessage, emptyDmConversation, findUser, gateway, guildPermissions, idleVoice, isCloseFriend, isEveryoneRole, isUnread, loadDmPins, loadGuilds, markChannelRead, markRead, mergeReadState, nativeShare, notificationSetting, notificationTarget, openDm, patchDmMessage, playFx, explainSuperRefusal, readReactions, readReadState, remember, replaceUser, resetVoice, rtc, run, screenCapture, sendAck, sessionExpired, setSoundboard, updatePoll, updateSettings, upsertRelationship, voiceConnection, voiceTarget, whisperWanted } from "./store";
import { stopWatching } from "./voiceSession";
import { findDmMessage } from "./messageActions";
import { holdsReaction } from "./superReactions";
import { AVATAR_MAX_BYTES, changeNotification, scheduleVolumeSync, setWhisper } from "./lateActions";
import { adoptCloseFriends, applyOwnUser, attemptImage, releaseHush, topRolePosition } from "./deferredActions";
import type { AppState, Attempt, ConversationKind, HomeView, LocalSet, MemberModerationRights, ReadMark, VoiceModerationRights } from "./store";

export function setLocalSet(set: LocalSet, userId: Id, on: boolean): void {
  const current = get(app).localSets;
  if (current[set].includes(userId) === on) {
    return;
  }
  const listed = on ? [...current[set], userId].slice(-LOCAL_SET_MAX) : current[set].filter((id) => id !== userId);
  const localSets = { ...current, [set]: listed };
  remember(LOCAL_SETS_KEY, JSON.stringify(localSets));
  app.update((state) => ({ ...state, localSets }));
  if (set === "videoBlocked" && on && get(app).watching.some((entry) => entry.userId === userId && entry.source === "camera")) {
    stopWatching(userId, "camera");
  }
  if (set === "soundboardMuted" && !on) {
    releaseHush(userId);
  }
}

export async function markConversationRead(kind: ConversationKind, conversationId: Id): Promise<void> {
  app.update((state) => ({
    ...markRead(state, conversationId),
    unreadMarkerId:
      kind === "channel" && state.activeChannelId === conversationId ? null : state.unreadMarkerId,
    dmUnreadMarkerId:
      kind === "dm" && state.activeDmId === conversationId ? null : state.dmUnreadMarkerId,
  }));
  await sendAck(kind, conversationId);
}

export function setReplyPing(ping: boolean): void {
  app.update((state) => ({ ...state, replyPing: ping }));
}

export function receiveReadState(payload: unknown): void {
  const acked = readReadState(payload);
  if (acked !== null) {
    mergeReadState(acked);
  }
}

export function setSoundFx(patch: SoundPrefsPatch): void {
  const soundfx = patchSoundPrefs(get(app).soundfx, patch);
  remember(SOUND_PREFS_KEY, JSON.stringify(soundfx));
  app.update((state) => ({ ...state, soundfx }));
}

export function setNotificationLevel(
  scope: NotificationScope,
  scopeId: Id | null,
  level: NotificationLevel | "default",
): void {
  const target = notificationTarget(scope, scopeId);
  if (level !== "default") {
    changeNotification(scope, scopeId, { level });
    return;
  }
  if (findSetting(get(app).settings, target.scope, target.scope_id) !== null) {
    updateSettings({ reset: [target] });
  }
}

export function unmuteNotifications(scope: NotificationScope, scopeId: Id | null): void {
  if (notificationSetting(get(app), scope, scopeId) !== null) {
    changeNotification(scope, scopeId, { muted_until: null });
  }
}

export function setSuppressEveryone(
  scope: NotificationScope,
  scopeId: Id | null,
  suppress: boolean,
): void {
  changeNotification(scope, scopeId, { suppress_everyone: suppress });
}

export function toggleWhisper(userId: Id): void {
  void setWhisper(toggledTarget(whisperWanted ?? get(app).whisper.targets, userId));
}

export function gatewayLatency(): Promise<number | null> {
  return gateway === null ? Promise.resolve(null) : gateway.ping();
}

export function setPoll(messageId: Id, poll: Poll): void {
  app.update((state) => updatePoll(state, messageId, () => poll));
}

export async function refreshGuilds(): Promise<void> {
  await run(loadGuilds);
}

export function failureText(failure: unknown): string {
  return describe(failure);
}

export function codeFailure(failure: unknown): string | null {
  if (!(failure instanceof api.ApiError)) {
    return null;
  }
  const known = failure.retryAfter === null ? CODE_FAILURES[failure.code ?? 0] : describe(failure);
  if (known !== undefined) {
    return known;
  }
  return failure.status === 403 ? "Action refusée : il vous manque la permission nécessaire." : null;
}

export async function removeChannel(channelId: Id): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteChannel(channelId);
    dropChannel(guildId, channelId);
    return true;
  });
  return outcome === true;
}

export async function befriend(userId: Id): Promise<boolean> {
  const relation = await run(() => api.requestFriendById(userId));
  if (relation === undefined) {
    return false;
  }
  app.update((state) => ({
    ...state,
    relationships: upsertRelationship(state.relationships, relation.user, relation.kind),
  }));
  return true;
}

export async function acceptFriendRequest(userId: Id): Promise<void> {
  const relation = await run(() => api.acceptFriend(userId));
  if (relation === undefined) {
    return;
  }
  app.update((state) => ({
    ...state,
    presences: relation.status
      ? { ...state.presences, [relation.user.id]: relation.status }
      : state.presences,
    relationships: upsertRelationship(state.relationships, relation.user, relation.kind),
  }));
}

export async function removeFriend(userId: Id): Promise<void> {
  await run(async () => {
    await api.removeRelationship(userId);
    app.update((state) => ({
      ...state,
      relationships: state.relationships.filter((entry) => entry.user.id !== userId),
    }));
  });
}

export async function blockFriend(userId: Id): Promise<void> {
  const relation = await run(() => api.blockUser(userId));
  if (relation === undefined) {
    return;
  }
  app.update((state) => ({
    ...state,
    relationships: upsertRelationship(state.relationships, relation.user, relation.kind),
  }));
}

export async function openDirectMessage(userId: Id): Promise<boolean> {
  try {
    const channel = await api.openDm([userId]);
    await openDm(channel);
    return true;
  } catch (failure) {
    if (sessionExpired(failure)) {
      return false;
    }
    if (failure instanceof api.ApiError && failure.status === 403) {
      void import("./failureExplain")
        .then((kit) => kit.explainDmRefusal(userId, failure))
        .catch(() => app.update((current) => ({ ...current, error: describe(failure) })));
    } else {
      app.update((current) => ({ ...current, error: describe(failure) }));
    }
    return false;
  }
}

export function sendGatewayOp(op: number, data: { channel_id?: Id; [field: string]: unknown }): boolean {
  return (data.channel_id === undefined || api.hooks.secret?.(data.channel_id) !== true) && gateway?.sendOp(op, data) === true;
}

export function showSaved(view: HomeView = "saved"): void {
  app.update((state) => ({
    ...state,
    mode: "home",
    homeView: view,
    ...emptyDmConversation(null),
  }));
}

export async function setIgnored(userId: Id, on: boolean): Promise<boolean> {
  const outcome = await run(async () => {
    adoptIgnores(await api.changeIgnore(userId, on));
    return true;
  });
  return outcome === true;
}

export function setDmReplyTarget(message: DmMessage | null): void {
  app.update((state) => ({ ...state, dmReplyTo: message }));
}

export async function removeDirectMessage(messageId: Id): Promise<boolean> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteDmMessage(target.dm_id, messageId);
    app.update((state) => dropDmMessage(state, messageId));
    return true;
  });
  return outcome === true;
}

export async function toggleDmReaction(messageId: Id, emoji: string, burst = false): Promise<void> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return;
  }
  const active = holdsReaction(target.reactions, emoji, burst);
  await run(async () => {
    try {
      const listed = active
        ? await api.removeDmReaction(target.dm_id, messageId, emoji, burst)
        : await api.addDmReaction(target.dm_id, messageId, emoji, burst);
      const reactions = readReactions(listed);
      app.update((state) =>
        patchDmMessage(state, messageId, (message) => ({ ...message, reactions })),
      );
    } catch (failure) {
      if (!explainSuperRefusal(failure, null)) {
        throw failure;
      }
    }
  });
}

export async function toggleDmPin(messageId: Id): Promise<void> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return;
  }
  const pinned = target.pinned !== true;
  await run(async () => {
    await api.setDmPinned(target.dm_id, messageId, pinned);
    app.update((state) => patchDmMessage(state, messageId, (message) => ({ ...message, pinned })));
    const { dmPinsOpen, activeDmId } = get(app);
    if (dmPinsOpen && activeDmId === target.dm_id) {
      await loadDmPins(target.dm_id);
    }
  });
}

export async function showLatestDmMessages(): Promise<void> {
  const { activeDmId, dms } = get(app);
  const channel = dms.find((entry) => entry.id === activeDmId);
  if (channel !== undefined) {
    await run(() => openDm(channel));
  }
}

export async function setCloseFriend(userId: Id, close: boolean): Promise<boolean> {
  const outcome = await run(async () => {
    const listed = close ? await api.addCloseFriend(userId) : await api.removeCloseFriend(userId);
    adoptCloseFriends(listed);
    return true;
  });
  return outcome === true;
}

export function toggleCloseFriend(userId: Id): Promise<boolean> {
  return setCloseFriend(userId, !isCloseFriend(get(app), userId));
}

export function richOf(state: AppState, userId: Id): RichPresence {
  return state.rich[userId] ?? NO_RICH;
}

export function setDndAllowCloseFriends(allowed: boolean): void {
  updateSettings({ ui: { dnd_allow_close_friends: allowed } });
}

export async function saveProfile(patch: ProfilePatch): Promise<boolean> {
  const updated = await run(() => api.updateProfile(patch));
  if (updated === undefined) {
    return false;
  }
  app.update((state) => replaceUser(state, updated));
  return true;
}

export function setUserVolume(userId: Id, percent: number): void {
  const bounded = clampPercent(percent);
  app.update((state) => {
    const userVolumes = { ...state.userVolumes };
    if (bounded === 100) {
      delete userVolumes[userId];
    } else {
      userVolumes[userId] = bounded;
    }
    remember(VOLUMES_KEY, JSON.stringify(userVolumes));
    return { ...state, userVolumes };
  });
  if (voiceConnection !== null && rtc !== null) {
    rtc.setPeerVolume(voiceConnection, userId, bounded / 100);
  }
  scheduleVolumeSync();
}

export async function changeShareProfile(profile: ShareProfile): Promise<void> {
  app.update((state) => ({ ...state, shareProfile: profile }));
  const track = screenCapture?.getVideoTracks()[0] ?? null;
  if (track === null) {
    return;
  }
  if (nativeShare !== null) {
    const { resolution, fps } = pickerDefaults(profile);
    await nativeShare.retarget(assembleShareProfile(resolution, fps, get(app).screenAudio));
  } else if (rtc !== null) {
    await track.applyConstraints(rtc.captureConstraints(profile)).catch(() => undefined);
  }
  if (voiceConnection !== null && rtc !== null) {
    await rtc.publishVideo(voiceConnection, "screen", track, profile).catch(() => false);
  }
}

export async function loadSounds(guildId: Id): Promise<void> {
  setSoundboard((soundboard) => ({ ...soundboard, loading: { ...soundboard.loading, [guildId]: true } }));
  const listed = await run(() => api.listSounds(guildId));
  setSoundboard((soundboard) => ({
    ...soundboard,
    loading: { ...soundboard.loading, [guildId]: false },
    sounds: listed === undefined ? soundboard.sounds : { ...soundboard.sounds, [guildId]: listed },
  }));
}

export function disconnectVoice(): void {
  const joined = voiceTarget !== null;
  const before = get(app);
  const call = before.voice.guildId === null && before.voice.channelId !== null ? before.calls[before.voice.channelId] : undefined;
  const hangUp = joined && callOthers(before, call) > 0;
  const userId = get(app).user?.id;
  resetVoice();
  app.update((state) => {
    const speaking = { ...state.speaking };
    if (userId !== undefined) {
      delete speaking[userId];
    }
    return { ...state, speaking, voice: idleVoice() };
  });
  if (joined) {
    playFx(hangUp ? "call.ended" : "voice.leave_self");
    void api.leaveVoice().catch(() => undefined);
  }
}

export function delegableRoles(state: AppState): Role[] {
  const self = state.user?.id;
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (self === undefined || guild === undefined || !grants(guildPermissions(state), MANAGE_GUILD)) {
    return [];
  }
  const top = topRolePosition(state, self);
  return state.roles
    .filter((role) => !isEveryoneRole(role) && role.position < top)
    .sort((left, right) => right.position - left.position);
}

export function mayRename(state: AppState, userId: Id): boolean {
  const self = state.user?.id;
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (self === undefined || guild === undefined || state.mode !== "guild") {
    return false;
  }
  if (userId === self) {
    return true;
  }
  if (guild.owner_id === userId || !grants(guildPermissions(state), MANAGE_NICKNAMES)) {
    return false;
  }
  return guild.owner_id === self || topRolePosition(state, self) > topRolePosition(state, userId);
}

export function voiceModerationRights(state: AppState, userId: Id): VoiceModerationRights {
  const none = { mute: false, deafen: false, move: false };
  const self = state.user?.id;
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (self === undefined || guild === undefined) {
    return none;
  }
  if (state.voiceStates[userId]?.guildId !== guild.id) {
    return none;
  }
  if (userId !== self) {
    if (guild.owner_id === userId) {
      return none;
    }
    if (guild.owner_id !== self && topRolePosition(state, self) <= topRolePosition(state, userId)) {
      return none;
    }
  }
  const granted = guildPermissions(state);
  return {
    mute: grants(granted, MUTE_MEMBERS),
    deafen: grants(granted, DEAFEN_MEMBERS),
    move: grants(granted, MOVE_MEMBERS),
  };
}

export function memberPermissions(state: AppState, userId: Id): number {
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (guild === undefined) {
    return 0;
  }
  if (guild.owner_id === userId) {
    return ALL_PERMISSIONS;
  }
  const held = state.memberRoles[userId] ?? [];
  return state.roles
    .filter((role) => isEveryoneRole(role) || held.includes(role.id))
    .reduce((mask, role) => mask | role.permissions, 0);
}

export function memberModerationRights(state: AppState, userId: Id): MemberModerationRights {
  const none = { kick: false, ban: false, timeout: false, untimeout: false };
  const self = state.user?.id;
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (self === undefined || guild === undefined || state.mode !== "guild") {
    return none;
  }
  if (userId === self || guild.owner_id === userId) {
    return none;
  }
  if (!state.members.some((member) => member.id === userId)) {
    return findUser(state, userId)?.bot === true ? { ...none, ban: grants(guildPermissions(state), BAN_MEMBERS) } : none;
  }
  if (guild.owner_id !== self && topRolePosition(state, self) <= topRolePosition(state, userId)) {
    return none;
  }
  const granted = guildPermissions(state);
  const silencer = grants(granted, MODERATE_MEMBERS);
  return {
    kick: grants(granted, KICK_MEMBERS),
    ban: grants(granted, BAN_MEMBERS),
    timeout: silencer && (memberPermissions(state, userId) & ADMINISTRATOR) === 0,
    untimeout: silencer,
  };
}

export async function changeAvatar(file: File, fields: Record<string, string> = {}): Promise<Attempt<User>> {
  if (file.size > AVATAR_MAX_BYTES) {
    return { ok: false, error: "Image trop volumineuse : 8 Mio au plus." };
  }
  const outcome = await attemptImage("avatar", AVATAR_MAX_BYTES, () => api.uploadAvatar(file, fields), {
    429: "Trop de changements d'avatar, réessayez plus tard",
  });
  if (outcome.ok) {
    applyOwnUser(outcome.value);
  }
  return outcome;
}

export async function changeBanner(file: File | null, fields: Record<string, string> = {}): Promise<Attempt<User>> {
  if (file !== null && file.size > api.BANNER_MAX_BYTES) {
    return { ok: false, error: "Image trop volumineuse : 10 Mio au plus." };
  }
  const outcome = await attemptImage(
    "banner",
    api.BANNER_MAX_BYTES,
    () => (file === null ? api.removeBanner() : api.uploadBanner(file, fields)),
    { 429: "Trop de changements d'image, réessayez plus tard" },
  );
  if (outcome.ok) {
    applyOwnUser(outcome.value);
  }
  return outcome;
}

function pendingRead(mark: ReadMark | undefined): boolean {
  return mark !== undefined && (isUnread(mark) || mark.mentionCount > 0 || mark.unreadCount > 0);
}

export async function markDmRead(): Promise<void> {
  const dmId = get(app).activeDmId;
  if (dmId === null) {
    return;
  }
  app.update((state) => ({ ...markRead(state, dmId), dmUnreadMarkerId: null, dmManualUnreadId: null }));
  await sendAck("dm", dmId);
}

export function dropOpenReply(): boolean {
  const state = get(app);
  const dropped =
    state.mode === "guild"
      ? state.replyTo !== null && state.replyTo.channel_id === state.activeChannelId
      : state.mode === "home" && state.dmReplyTo !== null && state.dmReplyTo.dm_id === state.activeDmId;
  if (dropped) {
    app.update((current) => (state.mode === "guild" ? { ...current, replyTo: null } : { ...current, dmReplyTo: null }));
  }
  return dropped;
}

export function markOpenConversationRead(): boolean {
  const state = get(app);
  if (state.user === null) {
    return false;
  }
  if (state.mode === "guild" && state.activeChannelId !== null) {
    if (!pendingRead(state.readStates[state.activeChannelId]) && state.unreadMarkerId === null) {
      return false;
    }
    void markChannelRead();
    return true;
  }
  if (state.mode === "home" && state.activeDmId !== null) {
    if (!pendingRead(state.readStates[state.activeDmId]) && state.dmUnreadMarkerId === null) {
      return false;
    }
    void markDmRead();
    return true;
  }
  return false;
}
