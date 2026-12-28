import * as api from "./apiAll";
import { get } from "svelte/store";
import { VOLUME_SYNC_DELAY_MS } from "./volumeSync";
import type { Account, AdminUser, AdminUserPatch, BackupReport, Id, InstanceInvite, InstancePrivacy, NotificationScope, NotificationSetting, PurgeReport, TotpEnabled, TotpSetup } from "./api";
import type { Inherited } from "./preferences";
import { findSetting } from "./preferences";
import { MUTE_CHOICES, inheritedLevel, muteEnd } from "./notificationChoices";
import type { UserActivity } from "./richPresence";
import type { ShareFailure } from "./shareFailures";
import type { ShareProfile } from "./webrtc";
import type { ShareChoice } from "./shareProfile";
import type { SourceRef } from "./screenPicker";
import type { NativeShare } from "./desktopCapture";
import { inviteCodeFrom } from "./invites";
import { onboardingPanel } from "./panels";
import { USE_SOUNDBOARD, grants } from "./permissions";
import { compactCode } from "./format";
import type { AudioPrefsPatch } from "./audioPrefs";
import { AUDIO_PREFS_KEY, gainOf, patchAudioPrefs, sameProcessing } from "./audioPrefs";
import { previewAllowed } from "./callSeal";
import { activityTimer, alertWatcher, app, applyAccount, applyLocalAudio, channelGuild, closeInviteLanding, CODE_FAILURES, describe, dropMessage, entries, explain, flushActivities, forgetGuild, guildPermissions, holdInvite, inviteLanding, nativeShare, notificationTarget, nowSeconds, openGuild, previewStop, profileOrigin, pushToTalk, recall, remember, reportOwnSpeech, rtc, run, screenCapture, SESSION_EXPIRED, sessionExpired, setActivityTimer, setAlertWatcher, setNativeShare, setPreviewStop, setScreenCapture, setSharedActivities, setSpeakingMonitor, setVolumesDirty, setWhisperWanted, sharedActivities, showBadge, speakingMonitor, stopSpeakingMonitor, updateSettings, voiceConnection, voiceEpoch, voiceInput, voiceTarget, VOLUMES_OWNER_KEY, volumesDirty, whisperWanted } from "./store";
import { beginBroadcast, endScreenShare, remembersShareChoice, shareFailures, speechThreshold } from "./voiceSession";
import type { AppState, Attempt, InviteOptions, InviteOutcome, SoundChoice } from "./store";
import type { ScreenShareOptions } from "./voiceSession";

export const ADDING_KEY = "rcord.addingAccount";

export const DEVICES_KEY = "rcord.devices";

const INVITE_INVALID = "Invitation invalide ou expirée";

const DEVICES_MAX = 20;

const DEVICE_TOKEN = /^[0-9a-f]{64}$/i;

export function deviceSlot(baseUrl: string, username: string): string {
  return `${baseUrl}|${username.toLowerCase()}`;
}

export function recallDevices(): Record<string, string> {
  const stored = recall(DEVICES_KEY);
  if (stored === null) {
    return {};
  }
  try {
    const parsed = JSON.parse(stored) as unknown;
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      return {};
    }
    return Object.fromEntries(
      Object.entries(parsed).filter(
        (entry): entry is [string, string] => typeof entry[1] === "string" && DEVICE_TOKEN.test(entry[1]),
      ),
    );
  } catch {
    return {};
  }
}

export function rememberDevice(baseUrl: string, username: string, deviceToken: string | null | undefined): void {
  if (typeof deviceToken !== "string" || !DEVICE_TOKEN.test(deviceToken)) {
    return;
  }
  const slot = deviceSlot(baseUrl, username);
  const devices = Object.entries(recallDevices()).filter(([key]) => key !== slot);
  devices.push([slot, deviceToken]);
  remember(DEVICES_KEY, JSON.stringify(Object.fromEntries(devices.slice(-DEVICES_MAX))));
}

let whisperQueue: Promise<unknown> = Promise.resolve();

let microphoneQueue: Promise<void> = Promise.resolve();

const ACTIVITY_SETTLE_MS = 1_500;

export function watchAlerts(watcher: (alert: { title: string; body: string }) => void): void {
  setAlertWatcher(watcher);
}

let volumeTimer: ReturnType<typeof setTimeout> | null = null;

export function scheduleVolumeSync(): void {
  setVolumesDirty(true);
  remember(VOLUMES_OWNER_KEY, get(app).user?.id ?? "");
  if (volumeTimer !== null) {
    clearTimeout(volumeTimer);
  }
  volumeTimer = setTimeout(() => {
    volumeTimer = null;
    setVolumesDirty(false);
    if (get(app).user !== null) {
      updateSettings({ ui: { user_volumes: get(app).userVolumes } });
    }
  }, VOLUME_SYNC_DELAY_MS);
}

export function inheritedNotificationLevel(
  state: AppState,
  scope: NotificationScope,
  scopeId: Id | null,
): Inherited {
  const guildId = scope === "channel" && scopeId !== null ? channelGuild(state, scopeId) : null;
  return inheritedLevel(state.settings, scope, guildId);
}

export function changeNotification(
  scope: NotificationScope,
  scopeId: Id | null,
  change: Partial<Pick<NotificationSetting, "level" | "muted_until" | "suppress_everyone">>,
): void {
  const state = get(app);
  const target = notificationTarget(scope, scopeId);
  if (target.scope !== "global" && target.scope_id === null) {
    return;
  }
  const current = findSetting(state.settings, target.scope, target.scope_id);
  const inherited = inheritedNotificationLevel(state, scope, scopeId);
  const base: NotificationSetting = current ?? {
    ...target,
    level: inherited.level,
    muted_until: null,
    suppress_everyone: inherited.suppress,
  };
  updateSettings({ notifications: [{ ...base, ...change, ...target }] });
}

export function muteNotifications(scope: NotificationScope, scopeId: Id | null, choice: string): void {
  const picked = MUTE_CHOICES.find((entry) => entry.id === choice);
  if (picked !== undefined) {
    changeNotification(scope, scopeId, { muted_until: muteEnd(picked, nowSeconds()) });
  }
}

export async function setWhisper(targets: Id[]): Promise<void> {
  setWhisperWanted(targets);
  const epoch = voiceEpoch;
  const sent = whisperQueue.then(() => run(() => api.setVoiceStream({ whisper_targets: targets })));
  whisperQueue = sent;
  const confirmed = await sent;
  if (confirmed !== undefined && epoch === voiceEpoch) {
    app.update((state) => ({ ...state, whisper: { ...state.whisper, targets } }));
    if (voiceConnection !== null && rtc !== null) {
      rtc.setWhisperTargets(voiceConnection, targets);
    }
  }
  if (whisperWanted === targets) {
    setWhisperWanted(null);
  }
}

export async function ringDmCall(dmId: Id): Promise<boolean> {
  const outcome = await run(async () => {
    await api.ringDmCall(dmId);
    return true;
  });
  return outcome === true;
}

export async function declineDmCall(dmId: Id): Promise<void> {
  const self = get(app).user?.id;
  if (self === undefined) {
    return;
  }
  app.update((state) => {
    const call = state.calls[dmId];
    if (call === undefined) {
      return state;
    }
    const ringing = call.ringing.filter((userId) => userId !== self);
    return { ...state, calls: { ...state.calls, [dmId]: { ...call, ringing } } };
  });
  await api.declineDmCall(dmId).catch(() => undefined);
}

export async function attempt<T>(
  task: () => Promise<T>,
  overrides: Partial<Record<number, string>> = {},
): Promise<Attempt<T>> {
  try {
    return { ok: true, value: await task() };
  } catch (failure) {
    if (sessionExpired(failure)) {
      return { ok: false, error: SESSION_EXPIRED };
    }
    return { ok: false, error: explain(failure, overrides) };
  }
}

export async function acceptInvite(input: string): Promise<boolean> {
  const outcome = await redeemInvite(input);
  if (!outcome.ok && outcome.applying !== true) {
    app.update((state) => (state.user === null ? state : { ...state, error: outcome.error }));
  }
  return outcome.ok;
}

export async function bulkDeleteMessages(channelId: Id, messageIds: Id[]): Promise<Attempt<number>> {
  if (messageIds.length < api.BULK_DELETE_MIN || messageIds.length > api.BULK_DELETE_MAX) {
    return {
      ok: false,
      error: `Sélectionnez entre ${api.BULK_DELETE_MIN} et ${api.BULK_DELETE_MAX} messages`,
    };
  }
  const outcome = await attempt(() => api.bulkDeleteMessages(channelId, messageIds), {
    400: `Sélection refusée : choisissez entre ${api.BULK_DELETE_MIN} et ${api.BULK_DELETE_MAX} messages du même salon`,
    403: "Vous n'avez plus la permission de gérer les messages de ce salon",
    404: "Salon introuvable : il a peut-être été supprimé",
    429: "Trop de suppressions à la suite, réessayez dans un instant",
  });
  if (!outcome.ok) {
    return outcome;
  }
  const deleted = entries(outcome.value?.ids).filter(api.isId);
  app.update((state) => deleted.reduce((next, messageId) => dropMessage(next, messageId), state));
  return { ok: true, value: deleted.length };
}

export function shareActivities(list: UserActivity[], inGuilds: boolean): void {
  setSharedActivities({ ...sharedActivities, list: list.slice(0, 2), inGuilds });
  if (activityTimer === null) {
    setActivityTimer(setTimeout(flushActivities, ACTIVITY_SETTLE_MS));
  }
}

export async function setMemberRole(userId: Id, roleId: Id, assigned: boolean): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.setMemberRole(guildId, userId, roleId, assigned);
    app.update((state) => {
      const held = (state.memberRoles[userId] ?? []).filter((id) => id !== roleId);
      return {
        ...state,
        memberRoles: { ...state.memberRoles, [userId]: assigned ? [...held, roleId] : held },
      };
    });
    return true;
  });
  return outcome === true;
}

export function profileReturnFocus(): HTMLElement | null {
  return profileOrigin !== null && profileOrigin.isConnected ? profileOrigin : null;
}

export function closeProfile(): void {
  app.update((state) => (state.profileCard === null ? state : { ...state, profileCard: null }));
}

const SHARE_STARTING = "Un partage est déjà en train de démarrer : attendez un instant, puis recommencez.";

let shareStarting = false;

export function holdShareFailures(): () => void {
  return shareFailures.hold();
}

export function takeShareFailure(): ShareFailure | null {
  return shareFailures.take();
}

function rememberShareChoice(profile: ShareProfile, audio: boolean): void {
  const { audio: prefs } = get(app);
  if (prefs.shareProfile !== profile || prefs.shareAudio !== audio) {
    setAudioPrefs({ shareProfile: profile, shareAudio: audio });
  }
}

async function clearForShare(stream: MediaStream, share: NativeShare | null): Promise<void> {
  const { releaseShare } = await import("./voiceAddons");
  await releaseShare(stream, share);
}

async function startAlone(start: () => Promise<boolean>): Promise<boolean> {
  if (get(app).screenSharing) {
    return true;
  }
  if (shareStarting) {
    if (shareFailures.route({ text: SHARE_STARTING, kind: null }) === "banner") {
      app.update((state) => ({ ...state, error: SHARE_STARTING }));
    }
    return false;
  }
  shareStarting = true;
  try {
    return await start();
  } finally {
    shareStarting = false;
  }
}

export function startScreenShare(profile: ShareProfile, options: ScreenShareOptions = {}): Promise<boolean> {
  return startAlone(() => shareFromBrowser(profile, options));
}

export function startNativeScreenShare(choice: ShareChoice, source: SourceRef): Promise<boolean> {
  return startAlone(() => shareFromDesktop(choice, source));
}

async function shareFromBrowser(profile: ShareProfile, options: ScreenShareOptions): Promise<boolean> {
  app.update((state) => ({ ...state, shareProfile: profile }));
  const withAudio = options.audio ?? get(app).audio.shareAudio;
  if (remembersShareChoice(options)) {
    rememberShareChoice(profile, withAudio);
  }
  let notice: string | null = null;
  let adopted: MediaStream | null = null;
  return beginBroadcast(
    "screen",
    async (media) => {
      const captured = await media.captureScreen(profile, withAudio, options.fps, {
        surface: options.surface ?? "any",
        onRetry: options.onRetry,
        onSilence: (text) => {
          notice = text;
          if (adopted !== null && adopted === get(app).localVideo.screen) {
            app.update((state) => ({ ...state, screenAudio: false, shareAudioNotice: text }));
          }
        },
      });
      await clearForShare(captured, null).catch((failure: unknown) => {
        media.stopStream(captured);
        throw failure;
      });
      return captured;
    },
    profile,
    (stream) => {
      for (const track of stream.getVideoTracks()) {
        track.addEventListener("ended", () => void endScreenShare(true), { once: true });
      }
      adopted = stream;
      adoptScreenStream(stream, null, notice);
    },
  );
}

async function shareFromDesktop(choice: ShareChoice, source: SourceRef): Promise<boolean> {
  app.update((state) => ({ ...state, shareProfile: choice.profile }));
  rememberShareChoice(choice.profile, choice.audio);
  const opened: { share: NativeShare | null; notice: string | null } = { share: null, notice: null };
  const started = await beginBroadcast(
    "screen",
    async () => {
      const module = await import("./desktopCapture");
      const share = await module.startNativeShare(choice, source, () => void endScreenShare(true));
      opened.share = share;
      opened.notice = share.audioIssue === null ? null : module.audioIssueText(share.audioIssue);
      await clearForShare(share.stream, share);
      return share.stream;
    },
    choice.profile,
    (stream) => adoptScreenStream(stream, opened.share, opened.notice),
  );
  if (!started) {
    await opened.share?.stop();
  }
  return started;
}

function adoptScreenStream(stream: MediaStream, share: NativeShare | null, notice: string | null): void {
  setNativeShare(share);
  setScreenCapture(stream);
  app.update((state) => ({
    ...state,
    screenSharing: true,
    screenAudio: stream.getAudioTracks().length > 0,
    shareAudioNotice: notice,
    localVideo: { ...state.localVideo, screen: stream },
  }));
  previewStop?.();
  setPreviewStop(null);
  if (get(app).voice.guildId !== null) {
    void import("./streamPreview").then((preview) => {
      if (get(app).localVideo.screen === stream && previewStop === null) {
        setPreviewStop(preview.startPreviewPublisher(stream, () => previewAllowed(get(app).voice)));
      }
    });
  }
}

function soundboardGranted(state: AppState): boolean {
  const guildId = voiceTarget?.guildId ?? null;
  if (guildId === null) {
    return true;
  }
  if (state.voiceChannelId !== null && state.activeChannelId === state.voiceChannelId) {
    return grants(state.channelPermissions, USE_SOUNDBOARD);
  }
  return state.activeGuildId === guildId ? grants(guildPermissions(state), USE_SOUNDBOARD) : true;
}

export function canPlaySounds(state: AppState): boolean {
  const { voice } = state;
  return (
    voice.connected &&
    voice.microphone &&
    !voice.muted &&
    !voice.deafened &&
    !voice.serverMuted &&
    !voice.serverDeafened &&
    soundboardGranted(state)
  );
}

export async function playSound(choice: SoundChoice): Promise<boolean> {
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null || !canPlaySounds(get(app))) {
    app.update((state) => ({
      ...state,
      error: "Rejoignez un salon vocal, micro et son actifs, pour jouer un son",
    }));
    return false;
  }
  const board = await import("./soundboard");
  const known = "builtin" in choice ? board.builtinSound(choice.builtin) !== null : true;
  const buffer =
    "builtin" in choice
      ? await board.builtinBuffer(choice.builtin)
      : await board.soundBuffer(`sound:${choice.sound.id}`, () => api.soundAudio(choice.sound.guild_id, choice.sound.id));
  if (buffer === null || !known) {
    app.update((state) => ({ ...state, error: "Ce son n'a pas pu être lu" }));
    return false;
  }
  const event = await run(() =>
    api.playSoundboard("builtin" in choice ? { builtin: choice.builtin } : { sound_id: choice.sound.id }),
  );
  if (event === undefined || voiceConnection !== connection) {
    return false;
  }
  showBadge(event.user_id, event.name, event.emoji, event.duration_ms);
  const volume = ("sound" in choice ? choice.sound.volume : 1) * (get(app).audio.soundboardVolume / 100);
  return media.playOutgoingSound(connection, buffer, volume, board.SOUND_MAX_SECONDS);
}

function noGuild<T>(): Attempt<T> {
  return { ok: false, error: "Aucun serveur sélectionné" };
}

export const AVATAR_MAX_BYTES = 8 * 1024 * 1024;

export async function loadAccount(): Promise<Attempt<Account>> {
  const outcome = await attempt(() => api.getAccount());
  if (outcome.ok) {
    applyAccount(outcome.value);
  }
  return outcome;
}

function renewDevice(deviceToken: string | null | undefined): void {
  const username = get(app).user?.username;
  if (username !== undefined) {
    rememberDevice(api.getBaseUrl(), username, deviceToken);
  }
}

export function changePassword(current: string, next: string): Promise<Attempt<number>> {
  return attempt(async () => {
    const changed = await api.changePassword(current, next);
    renewDevice(changed.device_token);
    return changed.revoked_sessions;
  }, {
    400: "Le nouveau mot de passe doit contenir entre 8 et 128 caractères",
    403: "Mot de passe actuel incorrect",
    429: "Trop de tentatives, réessayez dans quelques minutes",
  });
}

export const SECURITY_RATE_LIMITED = "Trop de tentatives, réessayez dans un instant";

function applyTotp(enabled: boolean): void {
  if (get(app).account === null) {
    void loadAccount();
    return;
  }
  app.update((state) =>
    state.account === null
      ? state
      : { ...state, account: { ...state.account, totp_enabled: enabled, backup_codes_outdated: false } },
  );
}

export function revokeSession(sessionId: Id): Promise<Attempt<number>> {
  return attempt(async () => (await api.revokeSession(sessionId)).revoked_sessions, {
    404: "Session introuvable ou déjà révoquée",
    429: SECURITY_RATE_LIMITED,
  });
}

export function revokeOtherSessions(): Promise<Attempt<number>> {
  return attempt(async () => (await api.revokeOtherSessions()).revoked_sessions, {
    429: SECURITY_RATE_LIMITED,
  });
}

export function setupTotp(password: string): Promise<Attempt<TotpSetup>> {
  return attempt(() => api.setupTotp(password), {
    400: "La double authentification est déjà activée",
    403: "Mot de passe incorrect",
    429: SECURITY_RATE_LIMITED,
    503: "La double authentification n'est pas disponible sur ce serveur : son administrateur doit d'abord poser RCORD_TOTP_SECRET",
  });
}

export async function enableTotp(code: string): Promise<Attempt<TotpEnabled>> {
  const outcome = await attempt(() => api.enableTotp(compactCode(code)), {
    400: "Aucune configuration en attente : relancez la configuration",
    403: "Code invalide",
    429: SECURITY_RATE_LIMITED,
  });
  if (outcome.ok) {
    renewDevice(outcome.value.device_token);
    applyTotp(true);
  }
  return outcome;
}

export async function disableTotp(password: string, code: string): Promise<Attempt<void>> {
  const outcome = await attempt(
    async () => {
      renewDevice((await api.disableTotp(password, compactCode(code))).device_token);
    },
    {
      400: "La double authentification n'est pas activée",
      403: "Mot de passe ou code incorrect",
      429: SECURITY_RATE_LIMITED,
    },
  );
  if (outcome.ok) {
    applyTotp(false);
  }
  return outcome;
}

export async function regenerateBackupCodes(password: string, code: string): Promise<Attempt<string[]>> {
  const outcome = await attempt(
    async () => (await api.regenerateBackupCodes(password, compactCode(code))).backup_codes,
    {
      400: "Saisissez le code à 6 chiffres affiché par votre application d'authentification",
      403: "Mot de passe ou code incorrect",
      429: SECURITY_RATE_LIMITED,
    },
  );
  if (outcome.ok) {
    applyTotp(true);
  }
  return outcome;
}

export function fetchInstancePrivacy(serverUrl: string): Promise<Attempt<InstancePrivacy>> {
  return attempt(() => api.fetchInstancePrivacy(serverUrl), {
    404: "Ce serveur ne publie pas de page de confidentialité",
  });
}

export function createAdminInvite(options: InviteOptions): Promise<Attempt<InstanceInvite>> {
  return attempt(() => api.createAdminInvite(options));
}

export function revokeAdminInvite(code: string): Promise<Attempt<void>> {
  return attempt(() => api.revokeAdminInvite(code));
}

export function updateAdminUser(userId: Id, patch: AdminUserPatch): Promise<Attempt<AdminUser>> {
  const self = get(app).user?.id === userId;
  return attempt(
    () => api.updateAdminUser(userId, patch),
    self && patch.is_disabled === true ? { 400: "Vous ne pouvez pas désactiver votre propre compte" } : {},
  );
}

export function revokeAdminUserSessions(userId: Id): Promise<Attempt<number>> {
  return attempt(async () => (await api.revokeAdminUserSessions(userId)).revoked_sessions);
}

export function resetAdminUserPassword(userId: Id, password: string): Promise<Attempt<number>> {
  return attempt(
    async () => (await api.resetAdminUserPassword(userId, password)).revoked_sessions,
    { 400: "Le mot de passe doit contenir entre 8 et 128 caractères" },
  );
}

export async function deleteAdminGuild(guildId: Id): Promise<Attempt<void>> {
  const outcome = await attempt(() => api.deleteAdminGuild(guildId));
  if (outcome.ok) {
    forgetGuild(guildId);
  }
  return outcome;
}

export function purgeInstance(): Promise<Attempt<PurgeReport>> {
  return attempt(() => api.purgeInstance());
}

export function backupInstance(): Promise<Attempt<BackupReport>> {
  return attempt(() => api.backupInstance());
}

async function reopenMicrophone(): Promise<void> {
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null) {
    return;
  }
  const state = get(app);
  const stream = await media.replaceMicrophone(connection, state.audioInputId, voiceInput(state).processing);
  if (stream === null || connection !== voiceConnection) {
    return;
  }
  stopSpeakingMonitor();
  setSpeakingMonitor(media.watchSpeaking(stream, reportOwnSpeech, speechThreshold));
  app.update((current) => ({ ...current, voice: { ...current.voice, microphone: true } }));
  applyLocalAudio();
}

export function queueMicrophone(): Promise<void> {
  microphoneQueue = microphoneQueue.then(reopenMicrophone, reopenMicrophone);
  return microphoneQueue;
}

export function setAudioPrefs(patch: AudioPrefsPatch): void {
  const before = get(app);
  const audio = patchAudioPrefs(before.audio, patch);
  remember(AUDIO_PREFS_KEY, JSON.stringify(audio));
  app.update((state) => ({ ...state, audio }));
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null) {
    return;
  }
  if (audio.inputVolume !== before.audio.inputVolume) {
    media.setInputGain(connection, gainOf(audio.inputVolume));
  }
  if (audio.outputVolume !== before.audio.outputVolume) {
    media.setOutputGain(connection, gainOf(audio.outputVolume));
  }
  const previous = voiceInput(before);
  const next = voiceInput(get(app));
  if (previous.pushToTalk && !next.pushToTalk) {
    pushToTalk?.release();
  }
  applyLocalAudio();
  if (!sameProcessing(previous.processing, next.processing)) {
    void queueMicrophone();
  }
}

export async function redeemInvite(input: string): Promise<InviteOutcome> {
  const code = inviteCodeFrom(input);
  if (code === null) {
    return { ok: false, invalid: true, error: INVITE_INVALID };
  }
  try {
    const accepted = await api.joinInvite(code);
    const joined = accepted.guild;
    const guilds = joined === undefined ? await api.listGuilds() : null;
    app.update((state) => {
      if (guilds !== null) {
        return { ...state, guilds };
      }
      return joined === undefined || state.guilds.some((guild) => guild.id === joined.id)
        ? state
        : { ...state, guilds: [...state.guilds, joined] };
    });
    await openGuild(accepted.guild_id);
    if (accepted.joined === true) {
      onboardingPanel.set({ guildId: accepted.guild_id, mode: "welcome" });
    }
    return { ok: true, guildId: accepted.guild_id };
  } catch (failure) {
    if (sessionExpired(failure)) {
      return { ok: false, invalid: false, error: SESSION_EXPIRED };
    }
    if (failure instanceof api.ApiError && (failure.status === 404 || failure.status === 410)) {
      return { ok: false, invalid: true, error: INVITE_INVALID };
    }
    if (failure instanceof api.ApiError && failure.code === 40174) {
      void import("./applicationScreen").then((screen) => screen.openApplication({ kind: "invite", code })).catch(() => undefined);
      return { ok: false, invalid: false, applying: true, error: "Ce serveur examine les candidatures : répondez au formulaire pour le rejoindre" };
    }
    if (failure instanceof api.ApiError && failure.status === 403) {
      return { ok: false, invalid: false, error: CODE_FAILURES[failure.code ?? 0] ?? "Vous ne pouvez pas rejoindre ce serveur" };
    }
    return { ok: false, invalid: false, error: describe(failure) };
  }
}

export async function confirmInvite(): Promise<void> {
  const current = get(inviteLanding);
  if (current === null || current.stage === "joining" || get(app).user === null) {
    return;
  }
  inviteLanding.set({ ...current, stage: "joining", error: null });
  const outcome = await redeemInvite(current.code);
  if (get(inviteLanding)?.code !== current.code) {
    return;
  }
  if (outcome.ok || outcome.applying === true) {
    closeInviteLanding();
    return;
  }
  holdInvite(null);
  inviteLanding.set({ code: current.code, stage: "card", error: outcome.error });
}
