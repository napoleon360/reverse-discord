import { ApiError, configure, getBaseUrl, request, toApiError } from "./api";
import type { Account, Id, Session, User } from "./api";

export type PasskeyInfo = {
  id: Id;
  label: string;
  algorithm: number;
  transports: string[];
  created_at: number;
  last_used_at: number | null;
};

export type Ceremony<T> = { publicKey: T; origin: string };

export type CreationOptions = {
  rp: { id: string; name: string };
  user: { id: string; name: string; displayName: string };
  challenge: string;
  pubKeyCredParams: { type: string; alg: number }[];
  timeout: number;
  excludeCredentials: { type: string; id: string; transports?: string[] }[];
  authenticatorSelection: { residentKey: string; requireResidentKey: boolean; userVerification: string };
  attestation: string;
};

export type RequestOptions = {
  challenge: string;
  timeout: number;
  rpId: string;
  allowCredentials: { type: string; id: string; transports?: string[] }[];
  userVerification: string;
};

export type RegistrationCredential = {
  id: string;
  rawId: string;
  type: string;
  response: { clientDataJSON: string; attestationObject: string; transports: string[] };
};

export type AuthenticationCredential = {
  id: string;
  rawId: string;
  type: string;
  response: { clientDataJSON: string; authenticatorData: string; signature: string; userHandle: string | null };
};

export type UsernameChanged = { user: User; username_changed_at: number; next_change_at: number };

export type QrStart = { challenge_id: Id; qr_token: string; qr_uri: string; poll_secret: string; expires_at: number };

export type QrState = "pending" | "scanned" | "approved" | "cancelled" | "expired";

export type QrPoll = { state: QrState; expires_at: number; session?: Session };

export type QrScan = {
  challenge_id: Id;
  requester: { ip_addr: string | null; user_agent: string | null; browser: string };
  expires_at: number;
};

export const USERNAME_COOLDOWN_CODE = 40123;

export class CooldownError extends Error {
  nextChangeAt: number;

  constructor(nextChangeAt: number) {
    super("Vous avez déjà changé de nom d'utilisateur récemment");
    this.name = "CooldownError";
    this.nextChangeAt = nextChangeAt;
  }
}

async function anonymous<T>(server: string, path: string, body: unknown): Promise<T> {
  configure({ baseUrl: server });
  return request<T>("POST", path, body, false);
}

export async function changeUsername(username: string): Promise<UsernameChanged> {
  try {
    return await request<UsernameChanged>("PATCH", "/users/@me/username", { username });
  } catch (failure) {
    if (failure instanceof ApiError && failure.code === USERNAME_COOLDOWN_CODE) {
      const match = /at (\d+)/.exec(failure.message);
      throw new CooldownError(match ? Number(match[1]) : 0);
    }
    throw failure;
  }
}

export function fetchAccount(): Promise<Account> {
  return request<Account>("GET", "/users/@me/account");
}

export async function setEmail(email: string): Promise<void> {
  await request<unknown>("PUT", "/users/@me/email", { email });
}

export async function resendEmail(): Promise<void> {
  await request<unknown>("POST", "/users/@me/email/resend");
}

export async function removeEmail(): Promise<void> {
  await request<unknown>("DELETE", "/users/@me/email", {});
}

export async function verifyEmail(server: string, token: string): Promise<void> {
  await anonymous<unknown>(server, "/auth/email/verify", { token });
}

export async function requestReset(server: string, email: string): Promise<void> {
  await anonymous<unknown>(server, "/auth/password-reset/request", { email });
}

export async function confirmReset(server: string, token: string, newPassword: string): Promise<void> {
  await anonymous<unknown>(server, "/auth/password-reset/confirm", { token, new_password: newPassword });
}

export function listPasskeys(): Promise<PasskeyInfo[]> {
  return request<PasskeyInfo[]>("GET", "/auth/passkeys");
}

export function startRegistration(): Promise<Ceremony<CreationOptions>> {
  return request<Ceremony<CreationOptions>>("POST", "/auth/passkeys/register/start", {});
}

export function finishRegistration(label: string, credential: RegistrationCredential): Promise<PasskeyInfo> {
  return request<PasskeyInfo>("POST", "/auth/passkeys/register/finish", { label, credential });
}

export async function removePasskey(id: Id): Promise<void> {
  await request<unknown>("DELETE", `/auth/passkeys/${id}`, {});
}

export function startPasskeyLogin(server: string): Promise<Ceremony<RequestOptions>> {
  return anonymous<Ceremony<RequestOptions>>(server, "/auth/passkeys/login/start", {});
}

export function finishPasskeyLogin(
  server: string,
  credential: AuthenticationCredential,
  deviceToken: string | undefined,
): Promise<Session> {
  return anonymous<Session>(server, "/auth/passkeys/login/finish", {
    credential,
    device_token: deviceToken,
  });
}

export function sudoOptions(): Promise<Ceremony<RequestOptions>> {
  return request<Ceremony<RequestOptions>>("POST", "/auth/sudo/passkey/options", {}, true, true);
}

export function sudoWithPasskey(credential: AuthenticationCredential): Promise<{ sudo_until: number | null }> {
  return request<{ sudo_until: number | null }>("POST", "/auth/sudo/passkey", { credential }, true, true);
}

export function qrStart(server: string): Promise<QrStart> {
  return anonymous<QrStart>(server, "/auth/qr/start", {});
}

export async function qrPoll(challengeId: Id, pollSecret: string): Promise<QrPoll> {
  const response = await fetch(`${getBaseUrl()}/api/v1/auth/qr/poll`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ challenge_id: challengeId, poll_secret: pollSecret }),
  });
  const text = await response.text();
  if (!response.ok) {
    throw toApiError(response.status, text);
  }
  return JSON.parse(text) as QrPoll;
}

export async function qrWithdraw(challengeId: Id, pollSecret: string): Promise<void> {
  await request<unknown>("POST", "/auth/qr/withdraw", { challenge_id: challengeId, poll_secret: pollSecret }, false);
}

export function qrScan(code: string): Promise<QrScan> {
  return request<QrScan>("POST", "/auth/qr/scan", { qr_token: code.trim() });
}

export async function qrApprove(challengeId: Id): Promise<void> {
  await request<unknown>("POST", "/auth/qr/approve", { challenge_id: challengeId });
}

export async function qrCancel(challengeId: Id): Promise<void> {
  await request<unknown>("POST", "/auth/qr/cancel", { challenge_id: challengeId });
}
