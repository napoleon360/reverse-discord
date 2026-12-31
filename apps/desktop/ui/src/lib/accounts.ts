import { get } from "svelte/store";
import * as api from "./api";
import type { Session, User } from "./api";
import {
  ACCOUNTS_MAX,
  ADDING_KEY,
  VAULT_KEY,
  accountsOn,
  canAdd,
  isSame,
  readVault,
  removeAccount,
  upsertAccount,
} from "./accountVault";
import type { SavedAccount } from "./accountVault";
import { forgetRooms } from "./sealMemory";
import { forgetSecrets } from "./secretMemory";
import { releaseSession, sessionVault, vaultHolds } from "./vaultGate";
import { ownerOf } from "./look";
import { oweErasure } from "./lookDebt";
import { activityLauncher, activityStage } from "./activityState";
import { closePanels } from "./panels";
import { app, finishSignOuts, oweSignOut, voiceConnection } from "./store";
import { enterSession, leaveSession } from "./accountActions";

const REFRESH_KEY = "rcord.refresh";

function server(): string {
  return api.getBaseUrl() === "" ? window.location.origin : api.getBaseUrl();
}

function load(): SavedAccount[] {
  try {
    return readVault(localStorage.getItem(VAULT_KEY));
  } catch {
    return [];
  }
}

function save(list: readonly SavedAccount[]): void {
  try {
    if (list.length === 0) {
      localStorage.removeItem(VAULT_KEY);
    } else {
      localStorage.setItem(VAULT_KEY, JSON.stringify(list));
    }
  } catch {
    return;
  }
}

function entryOf(user: User, refresh: string | null): SavedAccount {
  return {
    server: server(),
    id: user.id,
    username: user.username,
    display_name: user.display_name,
    avatar_url: user.avatar_url,
    refresh: api.SERVED_ORIGIN === null && !vaultHolds(server(), user.id) ? refresh : null,
    saved_at: Date.now(),
  };
}

function keep(entry: SavedAccount): boolean {
  const next = upsertAccount(load(), entry);
  if (next === null) {
    return false;
  }
  save(next);
  return true;
}

export function savedAccounts(): SavedAccount[] {
  return accountsOn(load(), server());
}

export function addingAccount(): boolean {
  try {
    return localStorage.getItem(ADDING_KEY) !== null;
  } catch {
    return false;
  }
}

export function enroll(session: Session): void {
  if (get(app).user?.id !== session.user.id) {
    return;
  }
  keep(entryOf(session.user, session.refresh_token ?? null));
  try {
    localStorage.removeItem(ADDING_KEY);
  } catch {
    return;
  }
}

async function rememberCurrent(): Promise<boolean> {
  const user = get(app).user;
  if (user === null) {
    return true;
  }
  if (api.SERVED_ORIGIN !== null) {
    await api.refreshSession();
  }
  let refresh: string | null = null;
  try {
    refresh = localStorage.getItem(REFRESH_KEY);
  } catch {
    refresh = null;
  }
  return keep(entryOf(get(app).user ?? user, refresh));
}

function present(target: SavedAccount, refresh: string | null): Promise<Session> {
  const body: Record<string, string> = { user_id: target.id };
  if (refresh !== null) {
    body.refresh_token = refresh;
  }
  return api.request<Session>("POST", "/auth/refresh", body, false);
}

function refused(failure: unknown): boolean {
  return failure instanceof api.ApiError && api.closesSession(failure);
}

async function renew(target: SavedAccount, leaving = false): Promise<Session> {
  const opening = sessionVault();
  if (opening === null) {
    return present(target, target.refresh);
  }
  const vault = await opening;
  let refusal: unknown = new api.ApiError(403, api.SESSION_CLOSED, "Session expirée");
  const latest = leaving && !vault.knows(target.server, target.id) ? target.refresh : null;
  const answer = await vault.renew<Session>(target.server, target.id, latest, (copy) =>
    present(target, copy).catch((failure: unknown) => {
      if (!refused(failure)) {
        throw failure;
      }
      refusal = failure;
      return "refused" as const;
    }),
  );
  if (typeof answer === "string") {
    throw refusal;
  }
  return answer;
}

function expired(target: SavedAccount): string {
  keep({ ...target, refresh: null });
  releaseSession(target.server, target.id);
  return `La session de ${target.display_name ?? target.username} a expiré sur cet appareil : reconnectez-vous à ce compte`;
}

async function leaveRoom(): Promise<void> {
  if (voiceConnection !== null) {
    await api.inTime(api.leaveVoice().catch(() => undefined), undefined);
  }
}

export async function switchTo(target: SavedAccount): Promise<string | null> {
  const current = get(app).user;
  if (current !== null && isSame(target, server(), current.id)) {
    return null;
  }
  if (!(await rememberCurrent())) {
    return `${ACCOUNTS_MAX} comptes au plus peuvent être enregistrés sur cet appareil`;
  }
  let session: Session;
  try {
    session = await renew(target);
  } catch (failure) {
    if (refused(failure)) {
      return expired(target);
    }
    return failure instanceof Error && failure.name === "VaultUnreadable"
      ? "Le coffre de Windows ne répond pas : le compte n'a pas été changé"
      : `${api.setupReason(failure) ?? "Serveur injoignable"} : le compte n'a pas été changé`;
  }
  if (session.user.id !== target.id) {
    return expired(target);
  }
  await leaveRoom();
  leaveSession();
  closePanels();
  activityStage.set(null);
  activityLauncher.set(null);
  keep(entryOf(session.user, session.refresh_token ?? null));
  await enterSession(session);
  return null;
}

export async function addAccount(): Promise<string | null> {
  const current = get(app).user;
  if (!canAdd(load(), server(), current?.id ?? null)) {
    return `${ACCOUNTS_MAX} comptes au plus peuvent être enregistrés sur cet appareil`;
  }
  if (!(await rememberCurrent())) {
    return `${ACCOUNTS_MAX} comptes au plus peuvent être enregistrés sur cet appareil`;
  }
  try {
    localStorage.setItem(ADDING_KEY, "1");
  } catch {
    return "Le stockage de ce navigateur est indisponible";
  }
  await leaveRoom();
  leaveSession();
  return null;
}

export async function forget(target: SavedAccount): Promise<void> {
  save(removeAccount(load(), target.server, target.id));
  forgetRooms(target.id);
  forgetSecrets(target.id);
  const look = ownerOf(target.id, target.server);
  oweErasure(look);
  void import("./lookMove").then((mover) => mover.forgetLook(look)).catch(() => undefined);
  if (target.server !== server()) {
    releaseSession(target.server, target.id);
    return;
  }
  try {
    const session = await renew(target, true);
    await fetch(`${api.getBaseUrl()}/api/v1/auth/logout`, {
      method: "POST",
      headers: { authorization: `Bearer ${session.token}` },
    });
  } catch (failure) {
    if (!(failure instanceof api.ApiError && failure.code === api.SESSION_CLOSED)) {
      oweSignOut(target.id, api.SERVED_ORIGIN !== null);
      finishSignOuts();
    }
  } finally {
    releaseSession(target.server, target.id);
  }
}

export function forgetSignedOut(userId: string): void {
  save(removeAccount(load(), server(), userId));
}
