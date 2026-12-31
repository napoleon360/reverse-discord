import { get } from "svelte/store";
import { readRich } from "./richPresence";
import type { CustomStatus } from "./richPresence";
import * as api from "./apiAll";
import type { Id, Report, ThemeName, SessionInfo, User } from "./apiAll";
import { isFontScale, setAppearance } from "./appearance";
import { setAvatarMotion } from "./avatarMotion";
import type { AvatarMotion } from "./avatarMotion";
import { gainOf } from "./audioPrefs";
import { EMBEDS_KEY, EMBEDS_OFF, EMBEDS_ON } from "./embedPrefs";
import { compactCode } from "./format";
import { lookOwner } from "./look";
import { oweErasure } from "./lookDebt";
import type { MicrophoneTest } from "./webrtc";
import { AUDIO_INPUT_KEY, AUDIO_OUTPUT_KEY, BASE_URL_KEY, VAULT_KEY, activationOf, app, applySystemCard, dropDmMessage, dropMessage, dropSession, holdInvite, inviteLanding, keepSession, loadRtc, nowSeconds, openGuild, recall, remember, rtc, run, seenKey, selectChannel, startSession, updateSettings, voiceConnection, voiceInput } from "./store";
import { ADDING_KEY, DEVICES_KEY, SECURITY_RATE_LIMITED, attempt, queueMicrophone, recallDevices, rememberDevice } from "./lateActions";
import { applyOwnUser, authFailure, mfaRequired, recallDevice, refreshAudioDevices } from "./deferredActions";
import type { Attempt } from "./store";
import { sessionVault } from "./vaultGate";

export function rememberedDevices(): string[] {
  return Object.keys(recallDevices());
}

export function forgetRememberedDevice(slot: string): void {
  const devices = Object.entries(recallDevices()).filter(([key]) => key !== slot);
  remember(DEVICES_KEY, JSON.stringify(Object.fromEntries(devices)));
}

export function adoptSystemCard(messageId: Id, card: api.SystemCard): void {
  applySystemCard({ message_id: messageId, card });
}

export function completeOnboarding(): void {
  updateSettings({ ui: { onboarding_completed: true } });
}

export function markRemindersSeen(): void {
  const state = get(app);
  const now = nowSeconds();
  if (state.user !== null) {
    remember(seenKey(state.user.id), String(now));
  }
  app.update((current) => ({ ...current, remindersSeenAt: now }));
}

export function chooseAvatarMotion(pref: AvatarMotion): void {
  setAvatarMotion(pref);
  if (get(app).user !== null) {
    updateSettings({ ui: { avatar_motion: pref } });
  }
}

export function chooseAppearance(change: {
  theme?: ThemeName;
  fontScale?: number;
  accent?: number | null;
}): void {
  if (get(app).user === null) {
    setAppearance({
      theme: change.theme,
      fontScale: isFontScale(change.fontScale) ? change.fontScale : undefined,
      accent: change.accent,
    });
    return;
  }
  const ui: api.UiSettingsPatch = {};
  if (change.theme !== undefined && change.theme !== get(app).settings.ui.theme) {
    ui.theme = change.theme;
  }
  if (change.accent !== undefined && change.accent !== (get(app).settings.ui.accent_color ?? null)) {
    ui.accent_color = change.accent;
  }
  if (
    isFontScale(change.fontScale) &&
    change.fontScale !== get(app).settings.ui.font_scale
  ) {
    ui.font_scale = change.fontScale;
  }
  if (Object.keys(ui).length > 0) {
    updateSettings({ ui });
  }
}

export function dismissEphemeral(messageId: Id): void {
  app.update((state) => dropDmMessage(dropMessage(state, messageId), messageId));
}

export async function signIn(
  mode: "login" | "register",
  baseUrl: string,
  username: string,
  password: string,
  inviteCode: string | null = null,
  totpCode: string | null = null,
  sheltered = false,
): Promise<boolean> {
  const outcome = await run(async () => {
    api.configure({ baseUrl });
    remember(BASE_URL_KEY, api.getBaseUrl());
    app.update((state) => ({ ...state, baseUrl: api.getBaseUrl() }));
    const name = username.trim();
    const code = compactCode(totpCode ?? "");
    let session: api.Session;
    const server = api.getBaseUrl();
    try {
      session =
        mode === "register"
          ? await api.register(name, password, inviteCode, sheltered)
          : await api.login(name, password, code === "" ? undefined : code, recallDevice(server, name));
    } catch (failure) {
      if (mode === "login" && mfaRequired(failure)) {
        app.update((state) => ({ ...state, mfaChallenge: name, error: null }));
        return false;
      }
      throw new Error(authFailure(mode, failure, code !== ""));
    }
    rememberDevice(server, name, session.device_token);
    await arrive(server, session);
    keepSession(session);
    await startSession(session.token, session.user);
    if (recall(VAULT_KEY) !== null || recall(ADDING_KEY) !== null) {
      void import("./accounts").then((accounts) => accounts.enroll(session));
    }
    return true;
  });
  return outcome === true;
}

export function useServer(baseUrl: string): string {
  api.configure({ baseUrl });
  remember(BASE_URL_KEY, api.getBaseUrl());
  app.update((state) => ({ ...state, baseUrl: api.getBaseUrl(), error: null }));
  return api.getBaseUrl();
}

export async function enterPasswordless(server: string, session: api.Session): Promise<void> {
  rememberDevice(server, session.user.username, session.device_token);
  await arrive(server, session);
  await enterSession(session);
  if (recall(VAULT_KEY) !== null || recall(ADDING_KEY) !== null) {
    void import("./accounts").then((accounts) => accounts.enroll(session));
  }
}

async function arrive(server: string, session: api.Session): Promise<void> {
  const vault = sessionVault();
  if (vault !== null) {
    await (await vault).arrive(server, session.user.id, session.refresh_token ?? null);
  }
}

export function leaveSession(): void {
  dropSession(null, true);
}

export async function enterSession(session: api.Session): Promise<void> {
  api.configure({
    token: session.token,
    refresh: api.SERVED_ORIGIN === null ? (session.refresh_token ?? null) : null,
  });
  keepSession(session);
  await startSession(session.token, session.user);
}

export function dismissMfaChallenge(): void {
  if (get(app).mfaChallenge !== null) {
    app.update((state) => ({ ...state, mfaChallenge: null }));
  }
}

export function requestInviteLogin(): void {
  const current = get(inviteLanding);
  if (current !== null) {
    holdInvite(current.code);
    inviteLanding.set({ ...current, stage: "login", error: null });
  }
}

export async function goToChannel(guildId: Id, channelId: Id): Promise<void> {
  const state = get(app);
  if (!state.guilds.some((guild) => guild.id === guildId)) {
    return;
  }
  if (state.activeGuildId !== guildId || state.channels.length === 0) {
    await run(() => openGuild(guildId, channelId));
    return;
  }
  if (state.mode !== "guild") {
    app.update((current) => ({ ...current, mode: "guild", profileCard: null }));
  }
  await selectChannel(channelId);
}

export function setShowEmbeds(shown: boolean): void {
  remember(EMBEDS_KEY, shown ? EMBEDS_ON : EMBEDS_OFF);
  app.update((state) => ({ ...state, showEmbeds: shown }));
}

export async function setCustomStatus(status: CustomStatus | null): Promise<boolean> {
  const outcome = await run(async () => {
    const view = await api.updateStatus({ custom_status: status });
    const userId = get(app).user?.id;
    if (userId !== undefined) {
      app.update((state) => ({
        ...state,
        rich: { ...state.rich, [userId]: readRich({ ...view, status: "online" }) },
      }));
    }
    return true;
  });
  return outcome === true;
}

export function setReceiveSystemAnnouncements(allowed: boolean): void {
  updateSettings({ ui: { receive_system_announcements: allowed } });
}

export function closeReport(): void {
  app.update((state) => (state.reportTarget === null ? state : { ...state, reportTarget: null }));
}

export async function submitReport(reason: string): Promise<Attempt<Report>> {
  const target = get(app).reportTarget;
  if (target === null) {
    return { ok: false, error: "Aucun signalement en cours" };
  }
  const body: api.ReportRequest =
    target.kind === "user"
      ? { target_user_id: target.userId, reason: reason.trim() }
      : { target_message_id: target.messageId, channel_id: target.channelId, reason: reason.trim() };
  return attempt(() => api.createReport(target.guildId, body), {
    400: "Indiquez une raison de 1 à 512 caractères",
    404: "Le message ou le membre signalé est introuvable",
    429: "Trop de signalements, réessayez plus tard",
  });
}

export async function deleteOwnAccount(password: string): Promise<Attempt<void>> {
  const look = lookOwner();
  const deleted = get(app).user?.id;
  const outcome = await attempt(() => api.deleteAccount(password), {
    400: "Vous possédez encore un ou plusieurs serveurs : transférez-les ou supprimez-les avant de supprimer votre compte",
    403: "Mot de passe incorrect",
    429: "Trop de tentatives, réessayez dans quelques minutes",
  });
  if (outcome.ok) {
    dropSession(null);
    if (deleted !== undefined) {
      void import("./accounts").then((accounts) => accounts.forgetSignedOut(deleted)).catch(() => undefined);
    }
    if (look !== null) {
      oweErasure(look);
      void import("./lookMove").then((mover) => mover.forgetLook(look)).catch(() => undefined);
    }
  }
  return outcome;
}

export async function clearAvatar(): Promise<Attempt<User>> {
  const outcome = await attempt(() => api.removeAvatar(), {
    429: "Trop de changements d'avatar, réessayez plus tard",
  });
  if (outcome.ok) {
    applyOwnUser(outcome.value);
  }
  return outcome;
}

export function fetchSessions(): Promise<Attempt<SessionInfo[]>> {
  return attempt(() => api.listSessions(), { 429: SECURITY_RATE_LIMITED });
}

export function exportAccountData(): Promise<Attempt<Blob>> {
  return attempt(() => api.exportData(), { 429: SECURITY_RATE_LIMITED });
}

export async function chooseAudioInput(deviceId: string | null): Promise<void> {
  remember(AUDIO_INPUT_KEY, deviceId);
  app.update((state) => ({ ...state, audioInputId: deviceId }));
  await queueMicrophone();
}

export async function chooseAudioOutput(deviceId: string | null): Promise<void> {
  remember(AUDIO_OUTPUT_KEY, deviceId);
  app.update((state) => ({ ...state, audioOutputId: deviceId }));
  if (voiceConnection !== null && rtc !== null) {
    await rtc.setOutputDevice(voiceConnection, deviceId);
  }
}

export async function retryVoiceGate(): Promise<boolean> {
  if (voiceConnection === null || rtc === null) {
    return false;
  }
  return rtc.retryVoiceGate(voiceConnection);
}

export async function testMicrophone(
  onLevel: (level: number, raw: number) => void,
  loopback: boolean,
  quiet: boolean = false,
  onSending: (sending: boolean) => void = () => undefined,
  onUngated: (ungated: boolean) => void = () => undefined,
): Promise<MicrophoneTest | null> {
  const media = await loadRtc();
  const state = get(app);
  const test = await media.startMicrophoneTest({
    deviceId: state.audioInputId,
    outputDeviceId: state.audioOutputId,
    loopback,
    processing: voiceInput(state).processing,
    gain: gainOf(state.audio.inputVolume),
    activation: activationOf(state),
    onLevel,
    onSending,
    onUngated,
  });
  if (test === null) {
    if (!quiet) {
      app.update((current) => ({ ...current, error: "Impossible d'ouvrir le microphone" }));
    }
    return null;
  }
  void refreshAudioDevices();
  return test;
}
