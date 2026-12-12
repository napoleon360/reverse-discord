import { get } from "svelte/store";
import * as api from "./api";
import type { DmChannel, Id, User } from "./api";
import { imageRefusal } from "./imageRefusal";
import type { ImageSlot } from "./imageRefusal";
import { displayName } from "./format";
import type { MentionDirectory } from "./markdown";
import type { AudioDevices } from "./webrtc";
import { CODE_FAILURES, SESSION_EXPIRED, app, describe, explain, hushTimers, isEveryoneRole, loadRtc, readCloseFriends, replaceUser, rolesOf, rtc, sessionExpired, voiceConnection } from "./store";
import { deviceSlot, recallDevices } from "./lateActions";
import type { AppState, Attempt } from "./store";

let dmDirectoryCache: { channel: DmChannel; directory: MentionDirectory } | null = null;

let deviceWatch: (() => void) | null = null;

export function recallDevice(baseUrl: string, username: string): string | undefined {
  return recallDevices()[deviceSlot(baseUrl, username)];
}

export function dmMentionDirectory(state: AppState): MentionDirectory {
  const channel = state.dms.find((entry) => entry.id === state.activeDmId);
  if (channel === undefined) {
    return { users: [], roles: [], channels: [], everyone: false };
  }
  if (dmDirectoryCache === null || dmDirectoryCache.channel !== channel) {
    const directory: MentionDirectory = {
      users: channel.recipients.map((user) => ({
        id: user.id,
        username: user.username,
        label: displayName(user),
      })),
      roles: [],
      channels: [],
      everyone: channel.is_group,
    };
    dmDirectoryCache = { channel, directory };
  }
  return dmDirectoryCache.directory;
}

export function authFailure(mode: "login" | "register", failure: unknown, withCode = false): string {
  if (!(failure instanceof api.ApiError)) {
    return describe(failure);
  }
  if (CODE_FAILURES[failure.code ?? 0] !== undefined) {
    return CODE_FAILURES[failure.code ?? 0];
  }
  if (failure.status === 429) {
    if (mode === "register") {
      return "Trop d'inscriptions récentes sur ce serveur, réessayez plus tard";
    }
    return withCode
      ? "Trop d'essais faux sur ce compte (mot de passe ou code) : vérifiez-les, ou réessayez dans 15 minutes au plus ; si ce n'est pas vous, changez votre mot de passe"
      : "Trop de demandes de connexion depuis ce poste : attendez quelques minutes avant de réessayer";
  }
  if (failure.status === 403 && failure.code === api.HTTPS_REQUIRED_CODE) {
    return "Ce serveur ne répond qu'en HTTPS : utilisez son adresse https://";
  }
  if (mode === "login") {
    if (failure.status === 401 && failure.code === api.MFA_INVALID_CODE) {
      return "Code de vérification invalide";
    }
    if (failure.status === 403) {
      return "Compte désactivé";
    }
    return failure.status === 401 ? "Nom d'utilisateur ou mot de passe incorrect" : describe(failure);
  }
  if (failure.status === 403) {
    return get(app).instance?.registration_mode === "closed"
      ? "Les inscriptions sont fermées sur ce serveur"
      : "Inscription refusée : code d'invitation invalide, expiré ou épuisé";
  }
  if (failure.status === 400) {
    return /taken/i.test(failure.message)
      ? "Ce nom d'utilisateur est déjà pris"
      : "Nom d'utilisateur : 2 à 32 lettres, chiffres, « _ », « - » ou « . » ; mot de passe : 12 à 128 caractères";
  }
  return describe(failure);
}

export function mfaRequired(failure: unknown): boolean {
  return (
    failure instanceof api.ApiError && failure.status === 401 && failure.code === api.MFA_REQUIRED_CODE
  );
}

export function adoptCloseFriends(value: unknown): void {
  if (!Array.isArray(value)) {
    return;
  }
  const closeFriends = readCloseFriends(value);
  app.update((state) => ({ ...state, closeFriends }));
}

export function releaseHush(userId: Id): void {
  const timer = hushTimers.get(userId);
  if (timer !== undefined) {
    clearTimeout(timer);
    hushTimers.delete(userId);
  }
  if (voiceConnection !== null && rtc !== null) {
    rtc.setPeerHushed(voiceConnection, userId, false);
  }
}

export function topRolePosition(state: AppState, userId: Id): number {
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (guild?.owner_id === userId) {
    return Number.POSITIVE_INFINITY;
  }
  const positions = rolesOf(state, userId)
    .filter((role) => !isEveryoneRole(role))
    .map((role) => role.position);
  return positions.length === 0 ? Number.NEGATIVE_INFINITY : Math.max(...positions);
}

export function applyOwnUser(user: User): void {
  app.update((state) => replaceUser(state, user));
}

export async function attemptImage<T>(
  slot: ImageSlot,
  ceiling: number,
  task: () => Promise<T>,
  overrides: Partial<Record<number, string>>,
): Promise<Attempt<T>> {
  try {
    return { ok: true, value: await task() };
  } catch (failure) {
    if (sessionExpired(failure)) {
      return { ok: false, error: SESSION_EXPIRED };
    }
    const precise =
      failure instanceof api.ApiError ? imageRefusal(slot, failure.code, failure.status, ceiling) : null;
    return { ok: false, error: precise ?? explain(failure, overrides) };
  }
}

export async function refreshAudioDevices(): Promise<AudioDevices> {
  const media = await loadRtc();
  if (deviceWatch === null) {
    deviceWatch = media.watchDevices(() => void refreshAudioDevices());
  }
  const devices = await media.listAudioDevices();
  app.update((state) => ({ ...state, audioDevices: devices }));
  return devices;
}
